//! (0.4.0) Taking secrets out of the files a reviewer's turn left, and finding them there.
//!
//! A reviewer reads the repository, and its event stream records what it read: a key in a file is then
//! in `handoffs/*.events.jsonl` too. While the turn runs its stream is written as it comes (the live
//! readers need it); at the end of the turn the file is replaced by its cleaned copy ([`clean_file`]).
//! The rules are those of [`super::redact`]. What is judged is what a reader gets, not only what the
//! file spells:
//!
//! * a JSON document (a reply, a store of C3) is cleaned in place, string value by string value
//!   ([`clean_document`]): its field names, its ids and its lists stay as they are. One that still holds
//!   something then is said to be not clean;
//! * an engine's event record ([`clean`]) is cleaned string by string, its field names too, and stays JSON;
//!   one that cannot be cleaned is withheld. A string that holds JSON itself is cleaned as a document;
//! * the texts a stream spreads over several records (the same field of the same kind of record, in
//!   order) are also judged joined, so a key split over two of them is found;
//! * a key that shows only once JSON escapes are decoded has no place of its own in the text: the line
//!   that holds it goes whole.
//!
//! * a piece of 16 or more characters of a value C3 knows exactly goes too, wherever it stands: the lines
//!   of a plain text and the different fields of a stream are not joined.
//!
//! Not found: a key a tool printed in another encoding, one known by its form only that is split over lines
//! or over texts of different fields, and a shorter piece of a known value.
//!
//! A file is read and replaced through the handle of its directory, which the caller holds
//! ([`c3_core::run_fs`]): no link below a task's directory is ever followed.
//!
//! `c3 consult --scan-secrets` runs the same pass over records that lie there already
//! ([`scan_handoffs`]). [`key_files`] looks, before a reviewer starts, for tracked files that hold a
//! key; [`links_outside`] for tracked links that lead out of the repository.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cap_std::fs::{Dir, Permissions};
use serde_json::Value;

use super::redact;
use crate::contain::{self, Kind};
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
    /// The kinds `text` still holds, because taking them out would change more than string values.
    pub left: Vec<String>,
}

impl Cleaned {
    /// Why the text is not clean, `None` when it is.
    pub fn not_clean(&self) -> Option<String> {
        (!self.left.is_empty()).then(|| {
            format!(
                "{} stands in a field name, in an id or only in the text as it is written, where C3 changes nothing; every other text value is clean: edit it by hand, or make the pattern narrower",
                self.left.join(", ")
            )
        })
    }
}

const BOM: char = '\u{feff}';

/// Whether `raw` is one JSON object or list.
fn is_document(raw: &str) -> bool {
    let body = raw.strip_prefix(BOM).unwrap_or(raw);
    body.trim_start().starts_with(['{', '[']) && serde_json::from_str::<Value>(body).is_ok()
}

/// Whether `raw` is one JSON value of any kind: what a JSON file, or a line of JSON lines, has to stay.
fn is_json(raw: &str) -> bool {
    let body = raw.strip_prefix(BOM).unwrap_or(raw);
    serde_json::from_str::<serde::de::IgnoredAny>(body).is_ok()
}

/// Clean one JSON document in place: every string value that can be cleaned is, every other byte stays. What
/// still matches then - a field name, an id, what only the text as it is written shows - is
/// [`Cleaned::left`].
pub fn clean_document(raw: &str) -> Cleaned {
    let mut c = Cleaned::default();
    let (mut from, mut line) = (0, 1);
    let strings = strings_of(raw);
    let texts: Vec<String> = strings
        .iter()
        .map(|s| serde_json::from_str(&raw[s.at.clone()]).unwrap_or_default())
        .collect();
    for (s, text) in strings.iter().zip(&texts) {
        line += raw[from..s.at.start].matches('\n').count();
        c.text.push_str(&raw[from..s.at.start]);
        from = s.at.end;
        let written = &raw[s.at.clone()];
        let name = |i: Option<usize>| i.map(|i| texts[i].as_str());
        let mut now = text.clone();
        let mut kinds = Vec::new();
        clean_string(name(s.name), &mut now, &mut kinds, true);
        c.hits.extend(kinds.iter().map(|kind| Hit {
            line,
            kind: kind.clone(),
        }));
        if kinds.is_empty() {
            c.text.push_str(written);
        } else if s.is_field || name(s.name.or(s.list)).is_some_and(is_id) {
            c.text.push_str(written);
            c.left.extend(kinds);
        } else {
            c.text.push_str(&Value::from(now).to_string());
        }
    }
    c.text.push_str(&raw[from..]);
    if !c.hits.is_empty() && !same_shape(raw, &c.text) {
        c.text = raw.to_string();
        c.left.extend(c.hits.iter().map(|h| h.kind.clone()));
    }
    // what only the text as it is written shows
    let mut rest = redact::clean_pieces(&c.text).map_or(Vec::new(), |(_, places)| places);
    if let Some(kind) = redact::key_in(&c.text) {
        let at = line_hits(&c.text, 1).into_iter().find(|h| h.kind == kind);
        rest.push((at.map_or(1, |h| h.line), kind));
    }
    for (line, kind) in rest {
        c.left.push(kind.clone());
        c.hits.push(Hit { line, kind });
    }
    c.left.sort();
    c.left.dedup();
    finish(c)
}

/// A string of a JSON text.
struct Written {
    /// Where it stands, with its quotes.
    at: std::ops::Range<usize>,
    is_field: bool,
    /// The field it is the value of, and the one it stands in a list of: places in [`strings_of`].
    name: Option<usize>,
    list: Option<usize>,
}

fn strings_of(raw: &str) -> Vec<Written> {
    let b = raw.as_bytes();
    let mut out: Vec<Written> = Vec::new();
    // the field whose value comes next, and that of every list open here (`None`: an object)
    let mut name = None;
    let mut lists: Vec<Option<usize>> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let start = i;
        i += 1;
        let list = lists.last().copied().flatten();
        match b[start] {
            b'[' => lists.push(name.take().or(list)),
            b'{' => {
                name = None;
                lists.push(None);
            }
            b']' | b'}' => {
                lists.pop();
            }
            b',' => name = None,
            b'"' => {
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i = (i + 1).min(b.len());
                let is_field = raw[i..].trim_start().starts_with(':');
                out.push(Written {
                    at: start..i,
                    is_field,
                    name: name.take(),
                    list,
                });
                if is_field {
                    name = Some(out.len() - 1);
                }
            }
            _ => {}
        }
    }
    out
}

/// The fields beside `id`, `*_id` and `*_ids` by which the ledger, the findings and a reply name a run, a
/// thread or a finding.
const REFERENCES: &[&str] = &[
    "consult_ref",
    "parent_thread",
    "same_as",
    "superseded_by",
    "supersedes",
    "thread",
    "thread_candidate",
    "unchecked_prior_blockers",
];

/// Whether a field names what others refer to: such a value is never changed in a document.
fn is_id(field: &str) -> bool {
    field == "id"
        || field.ends_with("_id")
        || field.ends_with("_ids")
        || REFERENCES.contains(&field)
}

/// Whether two JSON texts have the same fields, lists of the same length, the same ids and the same values
/// that are no strings.
fn same_shape(a: &str, b: &str) -> bool {
    fn same(field: &str, a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Object(x), Value::Object(y)) => {
                x.len() == y.len()
                    && x.iter()
                        .zip(y)
                        .all(|((k, v), (l, w))| k == l && same(k, v, w))
            }
            (Value::Array(x), Value::Array(y)) => {
                x.len() == y.len() && x.iter().zip(y).all(|(v, w)| same(field, v, w))
            }
            (Value::String(x), Value::String(y)) => !is_id(field) || x == y,
            _ => a == b,
        }
    }
    let read = |t: &str| serde_json::from_str::<Value>(t.strip_prefix(BOM).unwrap_or(t));
    matches!((read(a), read(b)), (Ok(a), Ok(b)) if same("", &a, &b))
}

/// Clean a text that is no stream of events: one JSON document as such, anything else by its lines.
pub fn clean_other(raw: &str) -> Cleaned {
    if is_document(raw) {
        clean_document(raw)
    } else {
        clean_lines(raw)
    }
}

/// [`clean_plain`], and the pieces of a known value.
fn clean_lines(raw: &str) -> Cleaned {
    let mut c = clean_plain(raw, 1);
    if let Some((clean, places)) = redact::clean_pieces(&c.text) {
        c.text = clean;
        c.hits
            .extend(places.into_iter().map(|(line, kind)| Hit { line, kind }));
    }
    finish(c)
}

/// [`clean_other`] for a text people read: a document that has to stay whole there is taken by its lines here.
pub fn clean_text_for_people(raw: &str) -> Cleaned {
    let c = clean_other(raw);
    if c.left.is_empty() {
        c
    } else {
        clean_lines(raw)
    }
}

/// Clean a file of a turn by what its name says it is: an engine's event stream, JSON, or a text.
fn clean_named(name: &OsStr, raw: &str) -> Cleaned {
    let name = name.to_string_lossy().to_ascii_lowercase();
    if name == "events.jsonl" || name.ends_with(".events.jsonl") {
        clean(raw)
    } else if name.ends_with(".jsonl") {
        clean_records(raw)
    } else if name.ends_with(".json") {
        clean_reply(raw)
    } else {
        clean_other(raw)
    }
}

/// Clean a reply: a JSON document as such. An engine's markdown, or JSON cut off, loses its values in place;
/// one line may be all of it, so a line that hides a key behind escapes is not dropped, it is
/// [`Cleaned::left`].
pub fn clean_reply(raw: &str) -> Cleaned {
    if is_json(raw) {
        return clean_document(raw);
    }
    let mut hits = line_hits(raw, 1);
    let kept = redact::replace_spans(raw, &redact::spans(raw));
    let (text, places, mut rest) = redact::clean_pieces_in_place(&kept);
    if let Some(kind) = redact::key_in(&text) {
        // where only the lines together show it: the first one
        let at = text.lines().position(|l| redact::key_in(l).is_some());
        rest.push((at.unwrap_or(0) + 1, kind));
    }
    let mut left: Vec<String> = rest.iter().map(|(_, kind)| kind.clone()).collect();
    left.sort();
    left.dedup();
    hits.extend(
        places
            .into_iter()
            .chain(rest)
            .map(|(line, kind)| Hit { line, kind }),
    );
    finish(Cleaned { text, hits, left })
}

/// Clean JSON lines that are no engine's events: every line is a document of its own, what stands between them
/// is taken together as [`clean_reply`] takes it. No line is dropped or withheld.
fn clean_records(raw: &str) -> Cleaned {
    if is_json(raw) {
        return clean_document(raw);
    }
    let mut parts: Vec<(usize, bool, String)> = Vec::new();
    for (i, line) in raw.split_inclusive('\n').enumerate() {
        let record = is_json(line);
        match parts.last_mut() {
            Some((_, false, text)) if !record => text.push_str(line),
            _ => parts.push((i, record, line.to_string())),
        }
    }
    let mut all = Cleaned::default();
    for (before, _, text) in parts {
        let c = clean_reply(&text);
        all.text.push_str(&c.text);
        all.left.extend(c.left);
        all.hits.extend(c.hits.into_iter().map(|h| Hit {
            line: h.line + before,
            ..h
        }));
    }
    // only the lines together show it
    if let Some(kind) = redact::key_in(&all.text).filter(|k| !all.left.contains(k)) {
        all.hits.push(Hit {
            line: 1,
            kind: kind.clone(),
        });
        all.left.push(kind);
    }
    all.left.sort();
    all.left.dedup();
    finish(all)
}

/// Clean an engine's event stream: JSON lines, whatever else a CLI printed between them. A record that
/// cannot be cleaned is withheld, so nothing is [`Cleaned::left`]. For a document or a text that is no
/// stream: [`clean_other`].
pub fn clean(raw: &str) -> Cleaned {
    if raw.trim().contains('\n') && is_document(raw) {
        // an engine that prints its event pretty-printed
        let mut c = clean_document(raw);
        if !c.left.is_empty() {
            c.left.clear();
            // a record like any other: its field names and ids are cleaned too
            let mut v =
                serde_json::from_str(raw.strip_prefix(BOM).unwrap_or(raw)).unwrap_or_default();
            c.text = Some(clean_value(&mut v, &mut Vec::new(), true))
                .filter(|whole| *whole)
                .map(|_| format!("{v:#}\n"))
                .filter(|t| redact::key_in(t).is_none() && redact::clean_pieces(t).is_none())
                .unwrap_or_else(|| format!("{}\n", withheld()));
        }
        return c;
    }

    let mut hits = Vec::new();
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
        if !clean_value(&mut v, &mut kinds, true) {
            v = withheld();
        }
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
            out[*i] = format!("{}\n", withheld());
        }
    }
    // the whole values first, over all records: a piece taken out before would hide the rest of it
    let mut record = records.iter().map(|(i, _)| *i).peekable();
    for (i, text) in out.iter_mut().enumerate() {
        let is_record = record.next_if_eq(&i).is_some();
        if let Some((clean, places)) = redact::clean_pieces(text) {
            // a block of plain lines stands at its first one
            hits.extend(places.into_iter().map(|(line, kind)| Hit {
                line: i + line,
                kind,
            }));
            *text = match serde_json::from_str::<Value>(&clean) {
                Err(_) if is_record => format!("{}\n", withheld()),
                _ => clean,
            };
        }
    }
    finish(Cleaned {
        text: out.concat(),
        hits,
        left: Vec::new(),
    })
}

fn finish(mut c: Cleaned) -> Cleaned {
    c.hits.sort();
    c.hits.dedup();
    c
}

/// The record that stands for one whose secret could not be taken out of it.
fn withheld() -> Value {
    serde_json::json!({
        "type": "c3",
        "subtype": "withheld",
        "reason": "C3 could not take a secret-shaped value out of this record, so it does not keep it",
    })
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
    Cleaned {
        text: out,
        hits,
        left: Vec::new(),
    }
}

/// Clean a text as a reader gets it: JSON as JSON, anything else by its lines. `kinds` gets what was in it.
fn clean_text(text: &str, kinds: &mut Vec<String>) -> String {
    if is_document(text) {
        let c = clean_document(text);
        if c.left.is_empty() {
            kinds.extend(c.hits.into_iter().map(|h| h.kind));
            return c.text;
        }
    }
    let c = clean_plain(text, 1);
    kinds.extend(c.hits.into_iter().map(|h| h.kind));
    c.text
}

/// Clean the texts of a JSON value C3 itself writes, its field names and ids aside; whether anything was taken
/// out.
pub fn clean_json(v: &mut Value) -> bool {
    let mut kinds = Vec::new();
    clean_value(v, &mut kinds, false);
    !kinds.is_empty()
}

/// Clean the string `s`, the value of the field `name`; with `pieces` of the pieces of a known value too.
fn clean_string(name: Option<&str>, s: &mut String, kinds: &mut Vec<String>, pieces: bool) {
    let before = kinds.len();
    let clean = clean_text(s, kinds);
    if kinds.len() > before {
        *s = clean;
    }
    // `"api_key": "<random>"`: the name that tells it stands in the field
    if name.is_some_and(|k| redact::is_named_value(k, s)) {
        kinds.push("named-value".to_string());
        *s = "[REDACTED:named-value]".to_string();
    }
    if let Some((clean, places)) = pieces.then(|| redact::clean_pieces(s)).flatten() {
        *s = clean;
        kinds.extend(places.into_iter().map(|(_, kind)| kind));
    }
}

/// `event`: a record of an engine. Its field names are cleaned too - `false` when that would make one field
/// of two -, and the pieces of a known value are left to [`clean`], which looks for whole values over all
/// records first. Any other value keeps its field names and its ids.
fn clean_value(v: &mut Value, kinds: &mut Vec<String>, event: bool) -> bool {
    match v {
        Value::String(s) => clean_string(None, s, kinds, !event),
        Value::Array(a) => {
            let mut ok = true;
            for x in a {
                ok &= clean_value(x, kinds, event);
            }
            return ok;
        }
        Value::Object(o) => {
            let mut ok = true;
            for (k, x) in o.iter_mut() {
                match x {
                    Value::String(_) if !event && is_id(k) => {}
                    Value::Array(a) if !event && is_id(k) && a.iter().all(Value::is_string) => {}
                    Value::String(s) => clean_string(Some(k), s, kinds, !event),
                    _ => ok &= clean_value(x, kinds, event),
                }
            }
            if event {
                let fields = o.len();
                *o = std::mem::take(o)
                    .into_iter()
                    .map(|(k, x)| (clean_text(&k, kinds), x))
                    .collect();
                ok &= o.len() == fields;
            }
            return ok;
        }
        _ => {}
    }
    true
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
/// same permissions). `Ok` says what was in it - nothing: the file stays untouched. `Err`: it is not clean -
/// something in it could not be taken out ([`Cleaned::left`]), or it is as it was, or as somebody else left it
/// meanwhile. The caller holds the file's directory, or one above
/// it ([`run_fs::hold`]); without that nothing is read.
pub fn clean_file(path: &Path) -> Result<Vec<Hit>, String> {
    all_clean(clean_in(&held_dir(path.parent().unwrap_or(path))?, path)?)
}

/// [`clean_file`] for a file in a directory that is no run's (the temporary directory).
pub fn clean_file_outside(path: &Path) -> Result<Vec<Hit>, String> {
    let parent = path.parent().unwrap_or(path);
    let dir = Dir::open_ambient_dir(parent, cap_std::ambient_authority())
        .map_err(|e| format!("{} cannot be opened ({e})", parent.display()))?;
    all_clean(clean_in(&dir, path)?)
}

fn all_clean(c: Cleaned) -> Result<Vec<Hit>, String> {
    c.not_clean().map_or(Ok(c.hits), Err)
}

/// The handle of the directory `dir`, which this process holds or reaches from one it holds.
fn held_dir(dir: &Path) -> Result<Dir, String> {
    run_fs::dir_of(dir)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| {
            format!(
                "{} is not held: it, or a directory above it, is a link or was not opened",
                dir.display()
            )
        })
}

/// What tells that a file is the one that was read, and unchanged.
type Version = (contain::FileId, u64, Option<std::time::SystemTime>);

/// The content and the version of the regular file `name` of `dir`, its permissions with them.
fn read_version(dir: &Dir, name: &OsStr) -> Result<(Vec<u8>, Version, Permissions), String> {
    let mut f = contain::open_file_in(dir, name).map_err(|e| e.to_string())?;
    let before = version(&f.metadata().map_err(|e| e.to_string())?);
    let mut raw = Vec::new();
    f.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let m = f.metadata().map_err(|e| e.to_string())?;
    if version(&m) != before || m.len() != raw.len() as u64 {
        return Err(CHANGED.to_string());
    }
    Ok((raw, before, m.permissions()))
}

fn version(m: &cap_std::fs::Metadata) -> Version {
    let at = m.modified().ok().map(|t| t.into_std());
    (contain::identity(m), m.len(), at)
}

const CHANGED: &str = "it was changed meanwhile and is left as it is";

/// Replace the file by what [`clean_named`] makes of it, when that is another text.
fn clean_in(dir: &Dir, path: &Path) -> Result<Cleaned, String> {
    redact::ready()?;
    let name = path.file_name().unwrap_or_default();
    let (raw, read, permissions) = read_version(dir, name)?;
    let was = String::from_utf8_lossy(&raw);
    let c = clean_named(name, &was);
    if c.hits.is_empty() || c.text == was {
        return Ok(c);
    }
    let mut tmp = OsString::from(".");
    tmp.push(name);
    tmp.push(format!(".{}.tmp", uuid::Uuid::new_v4().simple()));
    let mut f = contain::create_new_file_nofollow_in(dir, &tmp).map_err(|e| e.to_string())?;
    let write = || -> Result<(), String> {
        let e = |x: std::io::Error| x.to_string();
        f.set_permissions(permissions).map_err(e)?;
        f.write_all(c.text.as_bytes()).map_err(e)?;
        f.sync_all().map_err(e)?;
        drop(f);
        contain::race_point("clean-before-rename");
        let now = contain::open_file_in(dir, name)
            .map_err(|_| CHANGED.to_string())?
            .metadata()
            .map_err(e)?;
        if version(&now) != read {
            return Err(CHANGED.to_string());
        }
        dir.rename(&tmp, dir, name).map_err(e)
    };
    write().inspect_err(|_| {
        let _ = contain::remove_file_in(dir, &tmp);
    })?;
    Ok(c)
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

/// The files directly in `dir` (a task's `handoffs/`, which the caller holds) that hold a secret-shaped
/// value or cannot be read, by name; with `fix` each is cleaned in place. A link is not followed, it is
/// reported as unreadable.
pub fn scan_handoffs(dir: &Path, fix: bool) -> Result<Vec<FileHits>, String> {
    redact::ready()?;
    let handle = held_dir(dir)?;
    let mut out = Vec::new();
    for name in contain::list(&handle).map_err(|e| e.to_string())? {
        let kind = contain::entry(&handle, &name);
        if matches!(kind, Ok(Some(Kind::Dir) | None)) {
            continue;
        }
        let path = dir.join(&name);
        let (hits, error) = match kind {
            Ok(Some(Kind::File)) if fix => match clean_in(&handle, &path) {
                Ok(c) => {
                    let why = c.not_clean();
                    (c.hits, why)
                }
                Err(e) => match read_version(&handle, &name) {
                    Ok((raw, ..)) => (
                        clean_named(&name, &String::from_utf8_lossy(&raw)).hits,
                        Some(e),
                    ),
                    Err(_) => (Vec::new(), Some(e)),
                },
            },
            Ok(Some(Kind::File)) => match contain::read_file_in(&handle, &name) {
                Ok(raw) => (
                    clean_named(&name, &String::from_utf8_lossy(&raw)).hits,
                    None,
                ),
                Err(e) => (Vec::new(), Some(e.to_string())),
            },
            Err(e) => (Vec::new(), Some(e.to_string())),
            Ok(_) => (Vec::new(), Some(NO_FILE.to_string())),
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

/// Which files a reviewer will read: a revision's, or those that lie in the checkout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tree<'a> {
    Live,
    /// A commit, by its sha or `HEAD`.
    Rev(&'a str),
}

/// What [`key_files`] saw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyFiles {
    /// The tracked files that hold a key, repo-relative.
    pub files: Vec<String>,
    /// How many files it did not get to when its time was over.
    pub unread: usize,
    /// Text files over the size limit.
    pub large: Vec<String>,
    /// Files that could not be read.
    pub unreadable: Vec<String>,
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
        for (paths, why) in [
            (&self.large, "over 1 MB"),
            (&self.unreadable, "that could not be read"),
        ] {
            if !paths.is_empty() {
                out.push(format!(
                    "{} tracked file(s) {why} were not checked for keys: {}",
                    paths.len(),
                    named(paths)
                ));
            }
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

fn git(root: &Path, args: &[&str]) -> Command {
    let mut c = Command::new("git");
    c.arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        // a partial clone: what is not here is said, not fetched
        .env("GIT_NO_LAZY_FETCH", "1")
        .stdin(Stdio::null());
    c
}

/// An entry of a tree: its git mode, its object, its size (0 in a live checkout) and its path.
struct Entry {
    mode: String,
    object: String,
    size: u64,
    path: String,
}

/// The tracked files of `tree`, as git lists them.
fn entries(root: &Path, tree: Tree<'_>) -> Result<Vec<Entry>, String> {
    let mut c = match tree {
        Tree::Live => git(root, &["ls-files", "-z", "--stage"]),
        Tree::Rev(rev) => git(root, &["ls-tree", "-r", "-z", "-l", "--full-tree", rev]),
    };
    let out = c.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(match tree {
            Tree::Live => "git ls-files failed".to_string(),
            Tree::Rev(_) => "git ls-tree failed for the revision the reviewer reads".to_string(),
        });
    }
    // `<mode> <object> <stage>\t<path>` or `<mode> <type> <object> <size>\t<path>`
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter_map(|e| {
            let (meta, path) = e.split_once('\t')?;
            let f: Vec<&str> = meta.split_whitespace().collect();
            let live = tree == Tree::Live;
            Some(Entry {
                mode: f.first()?.to_string(),
                object: f.get(if live { 1 } else { 2 })?.to_string(),
                size: f.get(3).and_then(|s| s.parse().ok()).unwrap_or(0),
                path: path.to_string(),
            })
        })
        .collect())
}

const LINK: &str = "120000";
const SUBMODULE: &str = "160000";

/// The contents of git objects, one after the other, from one `git cat-file --batch`.
struct Blobs {
    /// `None` once somebody ended it: its pid may be another process's then.
    git: Arc<Mutex<Option<std::process::Child>>>,
    /// Its input and its output, `None` when they are closed.
    pipes: Option<(
        std::process::ChildStdin,
        BufReader<std::process::ChildStdout>,
    )>,
    until: Instant,
    /// Its end tells the clock of [`Blobs::start`] that nobody reads any more.
    _reading: std::sync::mpsc::Sender<()>,
}

impl Blobs {
    fn open(root: &Path, time: Duration) -> Result<Blobs, String> {
        Self::start(git(root, &["cat-file", "--batch"]), time)
    }

    /// git is ended after `time`, also while it is being read: that read fails. With everything below it:
    /// Git for Windows has a `git.exe` that starts the real one, which would hold the pipe.
    fn start(mut git: Command, time: Duration) -> Result<Blobs, String> {
        let spawned_at = chrono::Utc::now();
        let mut git = git
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let pipes = git.stdin.take().zip(git.stdout.take());
        let git = Arc::new(Mutex::new(Some(git)));
        let (reading, ended) = std::sync::mpsc::channel();
        let clocked = git.clone();
        std::thread::spawn(move || {
            if ended.recv_timeout(time) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                let mut git = clocked.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(mut git) = git.take() {
                    let _ = crate::bounded::stop_held_tree(git.id(), spawned_at);
                    let _ = git.kill();
                    let _ = git.wait();
                }
            }
        });
        Ok(Blobs {
            git,
            pipes: pipes.map(|(ask, out)| (ask, BufReader::new(out))),
            until: Instant::now() + time,
            _reading: reading,
        })
    }

    /// The first `max` bytes of `object`.
    fn read(&mut self, object: &str, max: u64) -> std::io::Result<Vec<u8>> {
        let broken = || std::io::Error::other("git cat-file gave no object");
        let (ask, out) = self.pipes.as_mut().ok_or_else(broken)?;
        writeln!(ask, "{object}")?;
        ask.flush()?;
        let mut head = String::new();
        out.read_line(&mut head)?;
        let size: u64 = head
            .split_whitespace()
            .nth(2)
            .and_then(|s| s.parse().ok())
            .ok_or_else(broken)?;
        let mut bytes = Vec::new();
        let kept = size.min(max);
        out.take(kept).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != kept {
            return Err(broken());
        }
        // the rest and the line end after it, not past the time either
        let mut rest = size - kept + 1;
        while rest > 0 {
            let part = out
                .fill_buf()?
                .len()
                .min(usize::try_from(rest).unwrap_or(usize::MAX));
            if part == 0 || Instant::now() >= self.until {
                return Err(broken());
            }
            out.consume(part);
            rest -= part as u64;
        }
        Ok(bytes)
    }
}

impl Drop for Blobs {
    fn drop(&mut self) {
        // without its pipes git ends by itself, also one that a wrapper started
        self.pipes = None;
        let mut git = self.git.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(mut git) = git.take() {
            let _ = git.kill();
            let _ = git.wait();
        }
    }
}

/// The tracked files of `tree` that hold a value which is a key by its own form ([`redact::is_key_kind`]):
/// text files up to 1 MB, for at most `time`.
pub fn key_files(root: &Path, tree: Tree<'_>, time: Duration) -> KeyFiles {
    let started = Instant::now();
    let failed = |e| KeyFiles {
        error: Some(e),
        ..Default::default()
    };
    let files = match redact::ready().and_then(|()| entries(root, tree)) {
        Ok(f) => f,
        Err(e) => return failed(e),
    };
    let mut blobs = match tree {
        Tree::Live => None,
        Tree::Rev(_) => match Blobs::open(root, time.saturating_sub(started.elapsed())) {
            Ok(b) => Some(b),
            Err(e) => return failed(e),
        },
    };
    let mut out = KeyFiles::default();
    for (i, f) in files.iter().enumerate() {
        if started.elapsed() >= time {
            out.unread = files.len() - i;
            break;
        }
        // a link is not followed
        if f.mode == LINK || f.mode == SUBMODULE {
            continue;
        }
        let read = match blobs.as_mut() {
            Some(b) => {
                // of a large one only as much as tells whether it is text
                let max = if f.size > KEY_FILES_MAX_BYTES {
                    BINARY_LOOK
                } else {
                    f.size
                };
                b.read(&f.object, max).map(|bytes| (bytes, f.size))
            }
            None => read_live(&root.join(&f.path)),
        };
        let (bytes, size) = match read {
            Ok(r) => r,
            // deleted in the checkout, or something else took its place
            Err(e) if blobs.is_none() && e.kind() == std::io::ErrorKind::NotFound => continue,
            // git was ended in the middle of it
            Err(_) if blobs.is_some() && started.elapsed() >= time => {
                out.unread = files.len() - i;
                break;
            }
            Err(_) => {
                out.unreadable.push(f.path.clone());
                continue;
            }
        };
        if super::discover::is_binary(&bytes[..bytes.len().min(BINARY_LOOK as usize)]) {
            continue;
        }
        if size > KEY_FILES_MAX_BYTES {
            out.large.push(f.path.clone());
        } else if redact::spans(&String::from_utf8_lossy(&bytes))
            .iter()
            .any(|s| redact::is_key_kind(&s.kind))
        {
            out.files.push(f.path.clone());
        }
    }
    out
}

/// How much of a file tells whether it is text.
const BINARY_LOOK: u64 = 8192;

/// A file of the checkout with its size, of a large one only the beginning. `NotFound`: there is no
/// regular file.
fn read_live(path: &Path) -> std::io::Result<(Vec<u8>, u64)> {
    let m = std::fs::symlink_metadata(path)?;
    if !m.is_file() {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    let max = if m.len() > KEY_FILES_MAX_BYTES {
        BINARY_LOOK
    } else {
        KEY_FILES_MAX_BYTES
    };
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(max)
        .read_to_end(&mut bytes)?;
    Ok((bytes, m.len()))
}

/// The tracked links of the checkout that lead out of it, as the repository spells them. An absolute
/// target always does.
pub fn links_outside(root: &Path) -> Vec<String> {
    entries(root, Tree::Live)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.mode == LINK)
        .filter(|e| {
            std::fs::read_link(root.join(&e.path))
                .is_ok_and(|target| leads_out(Path::new(&e.path), &target))
        })
        .map(|e| e.path)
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

    // A pattern that fits a field name, an id or only the JSON as it is written changes nothing in a document.
    #[test]
    fn a_document_keeps_its_shape_and_loses_its_keys() {
        let doc = "{\n  \"findings\": [\n    {\"id\": \"F01-1\", \"n\": 1.50, \"what\": \"key xlt_0123456789abcdef\"}\n  ],\n  \"findings\": [],\n  \"reference\": \"CASE-7\"\n}";
        // only the one string changes, byte for byte
        redact::install_for_this_test(&[], "xlt_[0-9a-f]{16,}");
        let c = clean_other(doc);
        assert_eq!(
            c.text,
            doc.replace("xlt_0123456789abcdef", "[REDACTED:project]")
        );
        assert_eq!((c.hits[0].line, c.left.len()), (3, 0));
        for pattern in [
            "^(findings|ratings|consults)$",
            "^F01-1$",
            r#""reference"\s*:\s*"CASE-[0-9]+""#,
        ] {
            redact::install_for_this_test(&[], pattern);
            // a real key in a value goes, what matches beside it stays and is named
            let with = |key: &str| doc.replace("xlt_0123456789abcdef", key);
            for line_end in ["\n", ""] {
                let on = |text: String| text.replace('\n', line_end);
                let (doc, want) = (on(with(&openai())), on(with("[REDACTED:openai-key]")));
                let c = clean_other(&doc);
                assert_eq!(c.text, want, "{pattern}");
                assert!(!c.hits.is_empty(), "{pattern}");
                assert!(c.not_clean().unwrap().contains("project"), "{pattern}");
            }
        }
        // so does a reference to an id, also in a list
        redact::install_for_this_test(&[], "^F01-1$");
        let refs = r#"{"finding_ids":["F01-1"],"same_as":"F01-1","topics":["F01-1"]}"#;
        let c = clean_other(refs);
        let want = refs.replace(
            r#""topics":["F01-1"]"#,
            r#""topics":["[REDACTED:project]"]"#,
        );
        assert_eq!(c.text, want);
        assert_eq!(c.left, ["project"]);
        let mut v: Value = serde_json::from_str(refs).unwrap();
        clean_json(&mut v);
        assert_eq!(v.to_string(), want);
        // a number holds no marker
        redact::install_for_this_test(&[("NUM_KEY", "12345678901234567890123456789012")], "");
        assert!(clean_other("{\"n\":123456789012345678}")
            .not_clean()
            .is_some());
        // what C3 holds in memory keeps its names and ids too
        redact::install_for_this_test(&[], "^(findings|F01-1|secret words)$");
        let mut v = serde_json::json!({"findings": [{"id": "F01-1", "what": "secret words"}]});
        assert!(clean_json(&mut v));
        assert_eq!(
            v,
            serde_json::json!({"findings": [{"id": "F01-1", "what": "[REDACTED:project]"}]})
        );
    }

    // In an engine's record a field name goes too, unless two would become one: then the record goes.
    #[test]
    fn two_field_names_of_an_event_never_become_one() {
        redact::install_for_this_test(&[], "^k[0-9]$");
        let c = clean("{\"k1\":1,\"b\":2}\n{\"k1\":1,\"k2\":2}\n");
        let v = json_lines(&c.text);
        assert_eq!(v[0], serde_json::json!({"[REDACTED:project]": 1, "b": 2}));
        assert_eq!(v[1]["subtype"], "withheld");
    }

    // A stream that is one pretty document loses the field name or the id that matches, not the rest.
    #[test]
    fn a_pretty_event_with_a_matching_field_keeps_the_rest() {
        redact::install_for_this_test(&[], "^(session|F01-1)$");
        let key = openai();
        let raw = serde_json::to_string_pretty(&serde_json::json!({
            "session": "s", "id": "F01-1", "text": format!("says {key}"), "n": 1
        }))
        .unwrap();
        let c = clean(&raw);
        let v: Value = serde_json::from_str(&c.text).unwrap();
        assert_eq!(
            v,
            serde_json::json!({
                "[REDACTED:project]": "s", "id": "[REDACTED:project]",
                "text": "says [REDACTED:openai-key]", "n": 1
            })
        );
        let kinds: Vec<&str> = c.hits.iter().map(|h| h.kind.as_str()).collect();
        assert_eq!(kinds, ["project", "project", "openai-key"]);
        assert_eq!((c.left.len(), clean(&c.text).hits.len()), (0, 0));
    }

    // A reply that is no JSON document keeps its line around a key behind escapes, and is named.
    #[test]
    fn a_markdown_reply_keeps_the_line_that_hides_a_key() {
        const LONG: &str = "q7Zp2Kd9Xw4Lm8Rt5Vb1Nc6Hs3Jf0Gyu";
        redact::install_for_this_test(&[("MISTRAL_API_KEY", LONG)], "");
        let piece = &LONG[..16];
        for hidden in [escaped(piece), escaped(LONG)] {
            let with = |p: &str| format!("**ACCEPT** {p} and {hidden}, the rest is right");
            let c = clean_named(OsStr::new("1.reply.json"), &with(piece));
            assert_eq!(c.text, with("<redacted:MISTRAL_API_KEY>"));
            assert_eq!(c.left, ["MISTRAL_API_KEY"]);
            assert_eq!(c, clean_reply(&with(piece)));
        }
        let c = clean_reply(&format!("one\n{piece} two\n"));
        assert_eq!(c.text, "one\n<redacted:MISTRAL_API_KEY> two\n");
        assert_eq!((c.hits[0].line, c.left.len()), (2, 0));
    }

    // Only an engine's event file loses a record; in any other JSON lines the line stays and is named.
    #[test]
    fn json_lines_that_are_no_events_lose_no_record() {
        redact::install_for_this_test(&[], "^(F01-1|k[0-9])$");
        let key = openai();
        let with = |key: &str| {
            format!(
                "{{\"n\":1}}\n{{\"id\":\"F01-1\",\"k1\":1,\"k2\":2,\"t\":\"{key}\"}}\ncut {key}\n"
            )
        };
        let c = clean_named(OsStr::new("notes.jsonl"), &with(&key));
        assert_eq!(c.text, with("[REDACTED:openai-key]"));
        assert_eq!(c.left, ["project"]);
        let lines: Vec<usize> = c.hits.iter().map(|h| h.line).collect();
        assert_eq!(lines, [2, 2, 3]);
        for name in ["01-x.events.jsonl", "events.jsonl"] {
            let c = clean_named(OsStr::new(name), &with(&key));
            assert!(c.text.contains("withheld") && c.left.is_empty(), "{name}");
        }
    }

    // A line may be any JSON value: only a string is changed, and what matches in another one is named.
    #[test]
    fn a_scalar_in_json_lines_stays_json() {
        redact::install_for_this_test(&[], "12345678|true");
        let key = openai();
        let with = |key: &str| {
            format!("{{\"n\":1}}\n12345678\n\"is {key}\"\n[12345678,\"{key}\"]\ntrue\nnull\n")
        };
        let c = clean_named(OsStr::new("cases.jsonl"), &with(&key));
        assert_eq!(c.text, with("[REDACTED:openai-key]"));
        assert_eq!(c.left, ["project"]);
        let lines: Vec<usize> = c.hits.iter().map(|h| h.line).collect();
        assert_eq!(lines, [2, 3, 4, 4, 5]);
        for raw in ["12345678", "[12345678]"] {
            let c = clean_named(OsStr::new("1.json"), raw);
            assert_eq!((c.text.as_str(), c.left.len()), (raw, 1));
        }
    }

    // The name of the file tells what it is: a reply is never withheld, on one line or cut off either.
    #[test]
    fn a_json_file_is_cleaned_or_said_to_be_not_clean() {
        redact::install_for_this_test(&[], "\"ref\":\"C[0-9]\"");
        let d = tempdir("json");
        let _held = hold(&d);
        let hidden = format!("\\u0067hp_{}", "a1B2c3D4".repeat(5));
        for (name, raw, clean) in [
            (
                "1.reply.json",
                "{\"ref\":\"C1\",\"x\":1}".to_string(),
                false,
            ),
            ("2.reply.json", format!("{{\"x\":1,\"y\":\"{hidden}"), false),
            (
                "3.events.jsonl",
                "{\"ref\":\"C1\",\"x\":1}".to_string(),
                true,
            ),
        ] {
            std::fs::write(d.join(name), &raw).unwrap();
            assert_eq!(clean_file(&d.join(name)).is_ok(), clean, "{name}");
            let now = std::fs::read_to_string(d.join(name)).unwrap();
            assert_eq!(now == raw, !clean, "{name}: {now}");
        }
        let left = scan_handoffs(&d, true).unwrap();
        assert!(left.iter().all(|f| f.error.is_some() && !f.hits.is_empty()));
        assert_eq!(left.len(), 2);
        let _ = std::fs::remove_dir_all(&d);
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
        assert!(
            scan_handoffs(&d, false).unwrap_err().contains("not held")
                && clean_file(&ev).unwrap_err().contains("not held"),
            "a directory nobody opened without following a link is not entered"
        );
        let _held = hold(&d);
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

    fn hold(d: &Path) -> run_fs::Held {
        run_fs::hold(
            d,
            Dir::open_ambient_dir(d, cap_std::ambient_authority()).unwrap(),
        )
    }

    // Somebody writes to the file, or puts another in its place, between the read and the rename: it stays
    // as he left it.
    #[test]
    fn a_file_that_changed_meanwhile_is_left() {
        with_key();
        for (step, want) in [
            ("write_append", format!("a {KEY}\nmore\n")),
            ("replace", "more\n".to_string()),
            // the same length: the time tells
            ("write", format!("b {KEY}\n")),
        ] {
            let d = tempdir("race");
            let _held = hold(&d);
            let f = d.join("01-x.md");
            std::fs::write(&f, format!("a {KEY}\n")).unwrap();
            std::thread::sleep(Duration::from_millis(20));
            let text = want.strip_prefix(&format!("a {KEY}\n")).unwrap_or(&want);
            // a hook line ends at the line break
            let text = text.trim_end();
            let point = format!("clean-before-rename|{step}:{}|{text}", f.display());
            {
                let _hook = c3_core::test_hooks::set_thread_hook(contain::RACE_HOOK, &point);
                assert_eq!(clean_file(&f).unwrap_err(), CHANGED, "{step}");
            }
            assert_eq!(
                std::fs::read_to_string(&f).unwrap().trim_end(),
                want.trim_end(),
                "{step}"
            );
            assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "{step}");
            // left alone it is cleaned
            clean_file(&f).unwrap();
            assert!(!std::fs::read_to_string(&f).unwrap().contains(KEY));
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    // 16 characters of a known value are enough, in lines and in fields that are never joined.
    #[test]
    fn a_piece_of_a_known_value_goes_too() {
        const LONG: &str = "q7Zp2Kd9Xw4Lm8Rt5Vb1Nc6Hs3Jf0Gyu";
        redact::install_for_this_test(&[("MISTRAL_API_KEY", LONG)], "");
        let (a, b) = LONG.split_at(16);
        let marker = "<redacted:MISTRAL_API_KEY>";
        let c = clean(&format!("one {a}\n{b} two\n"));
        assert_eq!(c.text, format!("one {marker}\n{marker} two\n"));
        assert_eq!(c.hits.iter().map(|h| h.line).collect::<Vec<_>>(), [1, 2]);

        let event = serde_json::json!({"type":"item","item":{"command": format!("echo {a}"), "aggregated_output": format!("{b}\n")}});
        for raw in [
            format!("{event}\n"),
            serde_json::to_string_pretty(&event).unwrap(),
        ] {
            let c = clean(&raw);
            assert!(!c.text.contains(a) && !c.text.contains(b), "{}", c.text);
            let v: Value = serde_json::from_str(&c.text).unwrap();
            assert_eq!(v["item"]["command"], format!("echo {marker}"));
            assert_eq!(clean(&c.text).hits, [], "nothing is left to find");
        }
        let mut v = event.clone();
        assert!(clean_json(&mut v));
        assert_eq!(v["item"]["aggregated_output"], format!("{marker}\n"));

        // behind escapes; and a number that cannot hold a marker takes its record with it
        let c = clean(&format!("x {}\nnext\n", escaped(a)));
        assert_eq!(c.text, "[REDACTED:MISTRAL_API_KEY]\nnext\n");
        redact::install_for_this_test(&[("NUM_KEY", "12345678901234567890123456789012")], "");
        let c = clean("{\"n\":123456789012345678}\n{\"n\":1}\n");
        assert_eq!(json_lines(&c.text)[0]["subtype"], "withheld");
        assert_eq!(json_lines(&c.text)[1]["n"], 1);

        // the documented limit: a shorter piece stays, and so does what only begins alike
        redact::install_for_this_test(&[("MISTRAL_API_KEY", LONG)], "");
        for short in [&LONG[..15], "q7Zp2Kd9Xw4Lm8Rq5Vb1Nc6H"] {
            assert_eq!(clean(short).hits, []);
        }
        // the other half of a whole value over two records goes with it, however short
        let parts = format!(
            "{{\"t\":\"{}\"}}\n{{\"t\":\"{}\"}}\n",
            &LONG[..5],
            &LONG[5..]
        );
        assert!(!clean(&parts).text.contains(&LONG[..5]));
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
        let k = key_files(&d, Tree::Live, KEY_FILES_TIME);
        assert_eq!(k.files, ["cfg.toml".to_string(), format!("{key}.txt")]);
        assert_eq!(
            (k.large.as_slice(), k.unread),
            (&["big.txt".to_string()][..], 0)
        );
        let w = k.warning().unwrap();
        assert!(w.contains("cfg.toml") && !w.contains(&key), "{w}");

        let cut = key_files(&d, Tree::Live, Duration::ZERO);
        assert_eq!(cut.unread, 5);
        assert!(cut.warning().unwrap().contains("cut short"));
        assert!(key_files(&d.join("nowhere"), Tree::Live, KEY_FILES_TIME)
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

    // A reviewer in a throwaway worktree reads the revision: a key in the commit is named although the
    // checkout lost it, and one the checkout alone has is none of its business.
    #[test]
    fn a_revision_is_looked_at_as_it_is_committed() {
        with_key();
        let d = tempdir("rev");
        git(&d, &["init", "-q"]);
        let key = openai();
        std::fs::write(d.join("a.txt"), format!("k = {key}\n")).unwrap();
        std::fs::write(d.join("b.txt"), "clean\n").unwrap();
        std::fs::write(d.join("empty.txt"), "").unwrap();
        std::fs::write(d.join("big.bin"), "\0".repeat(1024 * 1024 + 9)).unwrap();
        std::fs::write(d.join("big.txt"), "x".repeat(1024 * 1024 + 9)).unwrap();
        std::fs::write(d.join("z last.txt"), &key).unwrap();
        git(&d, &["add", "-A"]);
        let commit = [
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@e",
            "commit",
            "-qm",
            "x",
        ];
        git(&d, &commit);
        std::fs::remove_file(d.join("a.txt")).unwrap();
        std::fs::write(d.join("z last.txt"), "clean").unwrap();
        std::fs::write(d.join("b.txt"), &key).unwrap();
        assert_eq!(key_files(&d, Tree::Live, KEY_FILES_TIME).files, ["b.txt"]);
        let k = key_files(&d, Tree::Rev("HEAD"), KEY_FILES_TIME);
        assert_eq!(k.files, ["a.txt", "z last.txt"]);
        assert_eq!(
            (k.large, k.unreadable),
            (vec!["big.txt".to_string()], vec![])
        );
        let none = key_files(&d, Tree::Rev(&"0".repeat(40)), KEY_FILES_TIME);
        assert!(none.warning().unwrap().contains("not checked for keys"));
        let _ = std::fs::remove_dir_all(&d);
    }

    // A `git` that only starts the real one: that one holds the pipe and is ended too.
    #[cfg(unix)]
    #[test]
    fn a_wrapped_git_is_ended_with_what_it_started() {
        let mut sh = Command::new("sh");
        sh.args(["-c", "sleep 30; :"]);
        let started = Instant::now();
        let mut b = Blobs::start(sh, Duration::from_millis(200)).unwrap();
        assert!(b.read("x", 1).is_err());
        drop(b);
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
    }

    // The time limit holds while git still sends a large file too.
    #[test]
    fn a_large_blob_does_not_outlast_the_time() {
        redact::install_for_this_test(&[], "");
        let d = std::env::temp_dir().join(format!("c3-blob-time-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        git(&d, &["init", "-q"]);
        let big = std::fs::File::create(d.join("a.bin")).unwrap();
        big.set_len(400 * 1024 * 1024).unwrap();
        std::fs::write(d.join("b.txt"), "clean\n").unwrap();
        git(&d, &["add", "-A"]);
        let commit = [
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@e",
            "commit",
            "-qm",
            "x",
        ];
        git(&d, &commit);
        let k = key_files(&d, Tree::Rev("HEAD"), Duration::from_millis(100));
        assert_eq!((k.unread, k.unreadable), (2, vec![]));
        let _ = std::fs::remove_dir_all(&d);
    }

    // What was not looked at is said without a find beside it.
    #[test]
    fn files_not_looked_at_are_said_on_their_own() {
        let large = KeyFiles {
            large: vec!["dump.sql".into()],
            ..Default::default()
        };
        assert_eq!(
            large.warning().unwrap(),
            "1 tracked file(s) over 1 MB were not checked for keys: dump.sql"
        );
        let unreadable = KeyFiles {
            unreadable: vec!["locked.txt".into()],
            ..Default::default()
        };
        assert_eq!(
            unreadable.warning().unwrap(),
            "1 tracked file(s) that could not be read were not checked for keys: locked.txt"
        );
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
