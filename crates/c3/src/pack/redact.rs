//! The single outbound sanitizer (DESIGN §3 invariant 5, D8).
//!
//! Every outbound writer in the pack pipeline — snapshots, reviewer packs, explainer
//! packs — MUST pass file bodies through [`redact`] before they reach a file or a
//! provider. The `http` engine, telemetry and error strings reuse the same rules.
//!
//! The patterns are ported from eckSnapshot's `SecretScanner` (`fileUtils.js`) and the
//! xelth.rs `scanner.rs`, with the OpenRouter / JWT / bearer-header / private-key kinds
//! the C3 design names added. A match is replaced by `[REDACTED:<kind>]`; for the
//! keyword-assignment and bearer kinds only the secret *value* is replaced so the
//! surrounding line stays readable. A second, entropy-gated pass catches arbitrary
//! high-entropy literals assigned to key-shaped variable names.
//!
//! (0.2.5, F46-2/F45-1) The keyword-assignment rule ([`assignment_value_can_be_secret`]) takes
//! every quoted value of 8 or more characters - a plain word too (`password = "troubadour"`) -
//! with ONE narrow exception: under the bare keyword `auth` (a field that names a mode as often as
//! a credential) a value that is one single word of letters (one case, or one leading capital;
//! fewer than 24 of them - `"endpoint"`, `"subscription"`) is a setting, not a key. Every other
//! value under `auth` - a passphrase with spaces, a digit string, a key-shaped value - counts, and
//! `auth_token`, `authorization`, `api_key`, `password` and the rest keep the plain rule. Every
//! service-shaped key (`sk-...`, `ghp_...`, `AKIA...`, a JWT, a bearer token, a private key block)
//! is caught by its own rule whatever keyword stands before it.
//!
//! A vendor whose key has no form of its own (plain letters and digits, or two such parts with a dot) is
//! known by the name before the value only: the *named value* rule ([`named_value_is_random`]) takes an
//! unquoted or JSON-quoted value of 20 or more characters after a name that ends in `api_key`, `token`,
//! `secret` or `access_key` (`export X_API_KEY=...`, `"apiKey": "..."`, `x-api-key: ...`), when the value
//! looks random. A bare hash, a uuid, a variable reference, a placeholder, an absolute path and a call
//! stay. Accepted: a hex digest, a relative path or an identifier with such a run right after `token:` or
//! `secret:` is redacted too - nothing tells it from a key, and hiding too much is the safe side.
//!
//! (0.4.0) Two things are added to the built-in rules when a command starts ([`install`]): the values of
//! the key variables the roster names, so a key without a form of its own is known wherever it stands,
//! and the project's own patterns (`.c3/secret-patterns`).
//!
//! Limits (documented on purpose): this is a lexical scanner, not a vault. It cannot
//! find a secret that is split across lines (a private key block and the pieces of 16 or more characters
//! of a value known exactly aside), base64-of-a-secret, or a low-entropy
//! password that does not sit next to a keyword. Hard-ignoring `.env*` and key files at
//! discovery (see [`super::discover`]) is the first line of defence; this pass is the
//! second.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, OnceLock, RwLock};

use regex::Regex;

use crate::engines::qwen::KeyScrub;

/// What one redaction pass found and produced.
#[derive(Debug, Clone, Default)]
pub struct Redaction {
    /// The text with every secret replaced.
    pub text: String,
    /// Total number of replacements.
    pub count: usize,
    /// Replacements per kind, kind → count.
    pub by_kind: BTreeMap<String, usize>,
}

/// The single sanitizer. Returns the redacted text and the number of replacements
/// made — the count a pack records in its header and sidecar.
pub fn redact(text: &str) -> (String, usize) {
    let r = scan(text);
    (r.text, r.count)
}

/// The full report, kept for the header/sidecar and for the per-kind tests.
pub fn scan(text: &str) -> Redaction {
    let extra = extra();
    // (0.4.0) the keys C3 knows by value first, also where they stand behind escapes
    let mut out = std::borrow::Cow::Borrowed(text);
    let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
    for k in extra.values.iter().filter(|k| k.holds(text)) {
        out = k.clean(&out).into();
        by_kind.insert(
            k.name().to_string(),
            out.matches(&k.marker()).count().max(1),
        );
    }
    let spans = spans_with(&out, &extra);
    let mut out = replace_spans(&out, &spans);
    for s in &spans {
        *by_kind.entry(s.kind.clone()).or_insert(0) += 1;
    }
    if let Some((clean, places)) = extra.clean_pieces(&out) {
        out = clean;
        for (_, kind) in places {
            *by_kind.entry(kind).or_insert(0) += 1;
        }
    }
    let count = by_kind.values().sum();
    Redaction {
        text: out,
        count,
        by_kind,
    }
}

/// One secret-shaped place of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Span {
    pub at: std::ops::Range<usize>,
    pub kind: String,
    marker: String,
}

impl Span {
    pub fn marker(&self) -> &str {
        &self.marker
    }
}

/// `text` with every span replaced by its marker (`spans` as [`spans`] gives them: in order, none
/// overlapping another).
pub(crate) fn replace_spans(text: &str, spans: &[Span]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for s in spans {
        out.push_str(&text[from..s.at.start]);
        out.push_str(&s.marker);
        from = s.at.end;
    }
    out.push_str(&text[from..]);
    out
}

/// Every secret-shaped place of `text`, in order: the keys known by value, the project's patterns, the
/// built-in ones. Places that overlap are one, named by the first rule that found it.
pub(crate) fn spans(text: &str) -> Vec<Span> {
    spans_with(text, &extra())
}

fn spans_with(text: &str, extra: &Extra) -> Vec<Span> {
    let mut found: Vec<(usize, Span)> = Vec::new();
    let mut add = |at: std::ops::Range<usize>, kind: &str, marker: String| {
        if !at.is_empty() {
            let kind = kind.to_string();
            found.push((found.len(), Span { at, kind, marker }));
        }
    };
    let bracket = |kind: &str| format!("[REDACTED:{kind}]");
    for k in &extra.values {
        for at in k.places(text) {
            add(at, k.name(), k.marker());
        }
    }
    if !extra.patterns.is_empty() {
        let markers: Vec<_> = marker_re().find_iter(text).map(|m| m.range()).collect();
        for p in &extra.patterns {
            for m in p.find_iter(text).map(|m| m.range()) {
                // a pattern that also fits C3's own marker never takes one for a secret
                if !markers.iter().any(|k| k.start < m.end && m.start < k.end) {
                    add(m, PROJECT, bracket(PROJECT));
                }
            }
        }
    }
    for p in patterns() {
        for caps in p.re.captures_iter(text) {
            // A capture-group pattern redacts only the secret value inside the match; a whole-match
            // pattern everything it matched.
            if let Some(m) = caps.get(p.group.unwrap_or(0)) {
                if p.accept.is_none_or(|accept| accept(&caps)) {
                    add(m.range(), p.kind, bracket(p.kind));
                }
            }
        }
    }
    // Entropy-gated pass: long random literals assigned to KEY/TOKEN/SECRET/PASSWORD-shaped
    // names, even without a known service prefix (ported from the eckSnapshot second pass).
    for caps in entropy_re().captures_iter(text) {
        if let Some(m) = caps.get(2) {
            if shannon_entropy(m.as_str()) > 4.5 {
                add(m.range(), HIGH_ENTROPY, bracket(HIGH_ENTROPY));
            }
        }
    }
    found.sort_by_key(|(n, s)| (s.at.start, *n));
    let mut out: Vec<(usize, Span)> = Vec::new();
    for (n, s) in found {
        match out.last_mut() {
            Some((first, last)) if s.at.start < last.at.end => {
                let end = last.at.end.max(s.at.end);
                if n < *first {
                    (*first, last.kind, last.marker) = (n, s.kind, s.marker);
                }
                last.at.end = end;
            }
            _ => out.push((n, s)),
        }
    }
    out.into_iter().map(|(_, s)| s).collect()
}

/// The kind of a match of the project's own patterns (`.c3/secret-patterns`).
const PROJECT: &str = "project";
const HIGH_ENTROPY: &str = "high-entropy";

/// Whether a kind says "this is a key" by its own form (a vendor's prefix, a private key block, a value
/// C3 knows, a project pattern) and not by a name that stands before it.
pub(crate) fn is_key_kind(kind: &str) -> bool {
    !matches!(kind, "assignment" | "named-value" | "bearer" | HIGH_ENTROPY)
}

/// The kind of the first key (see [`is_key_kind`]) `text` holds, also behind up to 16 levels of JSON
/// escapes. C3's own markers are none.
pub(crate) fn key_in(text: &str) -> Option<String> {
    let mut cur = marker_re().replace_all(text, "\n").into_owned();
    for _ in 0..16 {
        if let Some(s) = spans(&cur).into_iter().find(|s| is_key_kind(&s.kind)) {
            return Some(s.kind);
        }
        cur = crate::engines::qwen::unescaped(&cur)?;
    }
    Some("escaped".to_string())
}

/// Whether `value` is a random value under a name such as `api_key` or `token` (a JSON field and its
/// string, which stand apart once the record is parsed).
pub(crate) fn is_named_value(name: &str, value: &str) -> bool {
    value.len() <= 1024
        && patterns()
            .iter()
            .find(|p| p.kind == "named-value")
            .is_some_and(|p| {
                let line = format!("\"{name}\":\"{value}\"");
                p.re.captures(&line)
                    .is_some_and(|c| named_value_is_random(&c))
            })
}

/// C3's own markers, as this module and [`KeyScrub`] write them.
fn marker_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\[REDACTED:[^\]\r\n]{1,64}\]|<redacted:[^>\r\n]{1,128}>").unwrap()
    })
}

/// `text` without the pieces of 16 or more characters of a value C3 knows, and where they were: line
/// (from 1) and kind. `None`: there is none. For a text whose whole values are out already: a whole one
/// beside its other half in the next record is found first by the caller, or the shorter half would stay.
pub(crate) fn clean_pieces(text: &str) -> Option<(String, Vec<(usize, String)>)> {
    extra().clean_pieces(text)
}

/// [`clean_pieces`] for a text that keeps its lines: the clean text, where the pieces were, and where one
/// behind escapes still is.
#[allow(clippy::type_complexity)]
pub(crate) fn clean_pieces_in_place(
    text: &str,
) -> (String, Vec<(usize, String)>, Vec<(usize, String)>) {
    let extra = extra();
    let (mut out, mut places, mut left) = (String::new(), Vec::new(), Vec::new());
    for (i, line) in text.split_inclusive('\n').enumerate() {
        let spans = extra.pieces(line);
        let clean = replace_spans(line, &spans);
        places.extend(spans.into_iter().map(|s| (i + 1, s.kind)));
        left.extend(extra.hidden_piece(&clean).map(|kind| (i + 1, kind)));
        out.push_str(&clean);
    }
    (out, places, left)
}

/// (0.4.0) What this machine and this repository add to the built-in rules; see [`install`].
#[derive(Default)]
struct Extra {
    /// The keys the roster names, by their values. They stay in this process's memory.
    values: Vec<KeyScrub>,
    /// Every eight bytes of those values, sorted, with the place they stand at: value, form, offset.
    grams: Vec<([u8; GRAM], usize, usize, usize)>,
    patterns: Vec<Regex>,
    /// Why the patterns of the project are missing.
    bad_patterns: Option<String>,
}

/// A piece of [`EXACT_MIN_CHARS`] holds one of the text's every eighth eight bytes whole.
const GRAM: usize = EXACT_MIN_CHARS / 2;

impl Extra {
    fn new(values: Vec<KeyScrub>, patterns: Vec<Regex>) -> Extra {
        let mut grams = Vec::new();
        for (v, k) in values.iter().enumerate() {
            for (f, form) in k.forms().iter().enumerate() {
                for (at, w) in form.as_bytes().windows(GRAM).enumerate() {
                    grams.push((w.try_into().unwrap_or_default(), v, f, at));
                }
            }
        }
        grams.sort_unstable();
        Extra {
            values,
            grams,
            patterns,
            bad_patterns: None,
        }
    }

    /// Where `text` holds a piece of a known value as it is written, in order, none overlapping another.
    fn pieces(&self, text: &str) -> Vec<Span> {
        if self.grams.is_empty() {
            return Vec::new();
        }
        let t = text.as_bytes();
        let mut found: Vec<(std::ops::Range<usize>, usize)> = Vec::new();
        for (i, w) in t.chunks_exact(GRAM).enumerate() {
            let first = self.grams.partition_point(|g| g.0.as_slice() < w);
            for (_, v, f, off) in self.grams[first..].iter().take_while(|g| g.0 == w) {
                let form = self.values[*v].forms()[*f].as_bytes();
                let at = i * GRAM;
                let left = (1..=at.min(*off))
                    .take_while(|n| t[at - n] == form[off - n])
                    .count();
                let right = t[at..]
                    .iter()
                    .zip(&form[*off..])
                    .take_while(|(a, b)| a == b)
                    .count();
                let (mut from, mut to) = (at - left, at + right);
                while !text.is_char_boundary(from) {
                    from += 1;
                }
                while !text.is_char_boundary(to) {
                    to -= 1;
                }
                if text[from..to].chars().count() >= EXACT_MIN_CHARS {
                    found.push((from..to, *v));
                }
            }
        }
        found.sort_by_key(|(r, _)| (r.start, std::cmp::Reverse(r.end)));
        let mut out: Vec<Span> = Vec::new();
        for (at, v) in found {
            match out.last_mut() {
                Some(last) if at.start < last.at.end => last.at.end = last.at.end.max(at.end),
                _ => out.push(Span {
                    at,
                    kind: self.values[v].name().to_string(),
                    marker: self.values[v].marker(),
                }),
            }
        }
        out
    }

    /// [`clean_pieces`]. A line that holds a piece only behind escapes goes whole.
    fn clean_pieces(&self, text: &str) -> Option<(String, Vec<(usize, String)>)> {
        if self.grams.is_empty() {
            return None;
        }
        let (mut out, mut places) = (String::new(), Vec::new());
        for (i, line) in text.split_inclusive('\n').enumerate() {
            let spans = self.pieces(line);
            let clean = replace_spans(line, &spans);
            places.extend(spans.into_iter().map(|s| (i + 1, s.kind)));
            match self.hidden_piece(&clean) {
                None => out.push_str(&clean),
                Some(kind) => {
                    let end = &line[line.trim_end_matches(['\n', '\r']).len()..];
                    out.push_str(&format!("[REDACTED:{kind}]{end}"));
                    places.push((i + 1, kind));
                }
            }
        }
        (!places.is_empty()).then_some((out, places))
    }

    /// The kind of a piece `text` holds behind JSON escapes.
    fn hidden_piece(&self, text: &str) -> Option<String> {
        if self.grams.is_empty() {
            return None;
        }
        let mut cur = crate::engines::qwen::unescaped(text)?;
        for _ in 0..16 {
            if let Some(s) = self.pieces(&cur).into_iter().next() {
                return Some(s.kind);
            }
            cur = crate::engines::qwen::unescaped(&cur)?;
        }
        None
    }
}

static EXTRA: RwLock<Option<Arc<Extra>>> = RwLock::new(None);

#[cfg(test)]
thread_local! {
    /// The additions of one test: the tests of this process run side by side.
    static TEST_EXTRA: std::cell::RefCell<Option<Arc<Extra>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn install_for_this_test(known: &[(&str, &str)], patterns: &str) {
    let extra = Extra::new(
        known.iter().filter_map(|(n, v)| exact(n, v)).collect(),
        parse_patterns(patterns).unwrap(),
    );
    TEST_EXTRA.with(|t| *t.borrow_mut() = Some(Arc::new(extra)));
}

fn extra() -> Arc<Extra> {
    #[cfg(test)]
    if let Some(e) = TEST_EXTRA.with(|t| t.borrow().clone()) {
        return e;
    }
    EXTRA
        .read()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .unwrap_or_default()
}

/// Whether this process knows all there is to look for. `Err`: why not - nothing may then be called clean:
/// [`install`] did not run here, or the project's patterns could not be used.
pub(crate) fn ready() -> Result<(), String> {
    #[cfg(test)]
    if TEST_EXTRA.with(|t| t.borrow().is_some()) {
        return Ok(());
    }
    match &*EXTRA.read().unwrap_or_else(|p| p.into_inner()) {
        None => Err("this process does not know the machine's keys".to_string()),
        Some(e) => e.bad_patterns.clone().map_or(Ok(()), Err),
    }
}

/// The shortest value of a key variable that is redacted by value: a shorter one could be a word.
const EXACT_MIN_CHARS: usize = 16;

/// The project's own patterns, one regular expression per line, `#` a comment.
pub const PATTERNS_FILE: &str = "secret-patterns";

/// (0.4.0) Before a command that writes or sends anything: from now on [`scan`] also takes out the
/// values of the variables `names` (those of 16 or more characters; `known` are values with the name
/// they go by) and what the patterns of `<state dir>/secret-patterns` match. `Err`: that file cannot be
/// read or a line of it is no usable pattern - named by its number, never by its text, which may hold a
/// key.
pub fn install(
    repo_root: &Path,
    names: &[String],
    known: &[(String, String)],
) -> Result<(), String> {
    // the values are known whatever that file is like: a command that only reads goes on without it
    let (patterns, outcome) = match project_patterns(repo_root) {
        Ok(p) => (p, Ok(())),
        Err(e) => (Vec::new(), Err(e)),
    };
    let mut values: Vec<KeyScrub> = Vec::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for n in names.iter().filter(|n| seen.insert(n)) {
        // a value that is not UTF-8 cannot stand in a text C3 writes
        if let Ok(v) = std::env::var(n) {
            values.extend(exact(n, &v));
        }
    }
    for (n, v) in known {
        values.extend(exact(n, v));
    }
    let mut extra = Extra::new(values, patterns);
    extra.bad_patterns = outcome.as_ref().err().cloned();
    *EXTRA.write().unwrap_or_else(|p| p.into_inner()) = Some(Arc::new(extra));
    outcome
}

fn exact(name: &str, value: &str) -> Option<KeyScrub> {
    (value.trim().chars().count() >= EXACT_MIN_CHARS)
        .then(|| KeyScrub::new(name, value))
        .flatten()
}

fn project_patterns(repo_root: &Path) -> Result<Vec<Regex>, String> {
    let Some(dir) = crate::state_dir::read_path(repo_root) else {
        return Ok(Vec::new());
    };
    let label = crate::state_dir::label(&dir, PATTERNS_FILE);
    let text = match std::fs::read_to_string(dir.join(PATTERNS_FILE)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{label} cannot be read ({e})")),
    };
    parse_patterns(&text).map_err(|(line, why)| {
        format!("line {line} of {label} {why}; fix or remove it - nothing was started")
    })
}

/// The patterns of a `secret-patterns` file; `Err`: the number of the first bad line and what is wrong.
fn parse_patterns(text: &str) -> Result<Vec<Regex>, (usize, String)> {
    let mut out = Vec::new();
    for (n, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let re = Regex::new(line).map_err(|e| {
            let why = match e {
                regex::Error::CompiledTooBig(_) => "is too large a pattern",
                _ => "is no valid regular expression",
            };
            (n + 1, why.to_string())
        })?;
        if re.is_match("") {
            return Err((n + 1, "matches the empty text".to_string()));
        }
        out.push(re);
    }
    Ok(out)
}

struct Pat {
    kind: &'static str,
    re: Regex,
    /// `Some(n)` = redact only capture group `n`; `None` = redact the whole match.
    group: Option<usize>,
    /// (capture-group patterns) A match counts only when this says so; `None` = every match.
    accept: Option<fn(&regex::Captures) -> bool>,
}

/// (0.2.5) Whether a value is one single word of letters: letters only, in one case (all lower,
/// all upper, or one capital and the rest lower), fewer than 24 letters - a longer run of letters
/// is no word, so a random lower-case key still counts as a possible secret.
fn is_single_word(v: &str) -> bool {
    let n = v.chars().count();
    if n == 0 || n >= 24 || !v.chars().all(char::is_alphabetic) {
        return false;
    }
    v.chars().all(char::is_lowercase)
        || v.chars().all(char::is_uppercase)
        || (v.chars().next().is_some_and(char::is_uppercase)
            && v.chars().skip(1).all(char::is_lowercase))
}

/// (0.2.5, F46-2/F45-1) The keyword-assignment rule's filter (group 1 the keyword, group 2 the
/// value, 8 or more characters): under `api_key`, `secret`, `password`, `passwd`, `pwd`, `token`,
/// `credential` and `authorization` every value is a secret - a plain word too (`password =
/// "troubadour"`). The one exception is the BARE keyword `auth`, which names a mode as often as a
/// secret (`auth = "endpoint"`, `auth: "subscription"`): there a value that is one single word of
/// letters ([`is_single_word`]) is a setting, and every other value - a passphrase with spaces, a
/// digit string, a key-shaped value - is a secret. A value that is C3's own redaction marker
/// (`[REDACTED:<kind>]`, `<redacted:<name>>`, as a saved `--diff` patch holds it) is never a secret, under any keyword -
/// so redacting twice changes nothing and the finish gate passes such a patch; a value an earlier
/// rule of the same scan already replaced part of keeps that rule's kind.
fn assignment_value_can_be_secret(caps: &regex::Captures) -> bool {
    let keyword = caps.get(1).map(|m| m.as_str()).unwrap_or("");
    let value = caps.get(2).map(|m| m.as_str()).unwrap_or("");
    if value.contains("[REDACTED:") || value.contains("<redacted:") {
        return false;
    }
    if keyword.eq_ignore_ascii_case("auth") {
        return !is_single_word(value);
    }
    true
}

/// Whether `v` holds a run of `min` or more letters and digits with both in it - what a random key has
/// and names, paths and words with hyphens do not.
fn has_random_run(v: &str, min: usize) -> bool {
    v.split(|c: char| !c.is_ascii_alphanumeric()).any(|run| {
        run.len() >= min
            && run.bytes().any(|b| b.is_ascii_digit())
            && run.bytes().any(|b| b.is_ascii_alphabetic())
    })
}

/// The filter of the prefix rules whose prefix alone could begin an ordinary hyphenated name (group 1
/// the key).
fn key_is_random(caps: &regex::Captures) -> bool {
    caps.get(1).is_some_and(|k| has_random_run(k.as_str(), 12))
}

/// The filter of the named value rule (group 1 the value, group 2 the character after it): a value that
/// goes on as code (`resolve_token(`, `config::`, `map[`) or into another rule's marker is none, nor is
/// a placeholder, a path or a value without a random run.
fn named_value_is_random(caps: &regex::Captures) -> bool {
    let value = caps.get(1).map(|m| m.as_str()).unwrap_or("");
    let next = caps.get(2).map(|m| m.as_str()).unwrap_or("");
    if matches!(next, "(" | "[" | "{" | ":" | "<" | "$" | "%") {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    if ["your", "example", "placeholder", "changeme", "xxxx", "..."]
        .iter()
        .any(|word| lower.contains(word))
    {
        return false;
    }
    has_random_run(value, 8) && shannon_entropy(value) >= 3.0
}

fn patterns() -> &'static [Pat] {
    static PATS: OnceLock<Vec<Pat>> = OnceLock::new();
    PATS.get_or_init(|| {
        vec![
            // Private key blocks first: to the END line, else (a cut block) every long run of
            // base64 that follows. The line breaks may be escaped, the lines numbered or marked by a diff.
            Pat {
                kind: "private-key",
                re: Regex::new(concat!(
                    r"-----BEGIN (?:RSA |EC |DSA |OPENSSH |PGP |ENCRYPTED )?PRIVATE KEY(?: BLOCK)?-----",
                    r#"(?:[A-Za-z0-9+/=:,.()|>"'→\\\s-]*?-----END (?:[A-Z]+ )?PRIVATE KEY(?: BLOCK)?-----"#,
                    r#"|(?:[\\\s"'+,|>→0-9:nr]*[A-Za-z0-9+/=]{40,})*)"#
                ))
                .unwrap(),
                group: None,
                accept: None,
            },
            // OpenRouter keys (sk-or-...) before the generic OpenAI sk- rule.
            Pat {
                kind: "openrouter-key",
                re: Regex::new(r"sk-or-[a-zA-Z0-9-]{20,}").unwrap(),
                group: None,
                accept: None,
            },
            Pat {
                kind: "anthropic-key",
                re: Regex::new(r"\bsk-ant-[a-zA-Z0-9_-]{20,}").unwrap(),
                group: None,
                accept: None,
            },
            // The old form, and the ones with a word in front (`sk-proj-...`), whose random part holds
            // `-` and `_` too.
            Pat {
                kind: "openai-key",
                re: Regex::new(
                    r"\bsk-(?:proj|svcacct|admin)-[a-zA-Z0-9_-]{20,}|sk-[a-zA-Z0-9]{32,}",
                )
                .unwrap(),
                group: None,
                accept: None,
            },
            // `sk-<short word>-...`: Alibaba Model Studio's plan keys (`sk-sp-`) and workspace keys
            // (`sk-ws-`), as Qwen Code names them, and whoever else spells a key so.
            Pat {
                kind: "sk-key",
                re: Regex::new(r"\b(sk-[a-z]{2,8}-[a-zA-Z0-9._-]{20,})").unwrap(),
                group: Some(1),
                accept: Some(key_is_random),
            },
            // Xiaomi MiMo's token plan keys, by its documentation (its other keys are `sk-...`).
            Pat {
                kind: "mimo-key",
                re: Regex::new(r"\b(t{1,2}p-[a-zA-Z0-9_-]{20,})").unwrap(),
                group: Some(1),
                accept: Some(key_is_random),
            },
            // xAI, as the Grok CLI's own documentation shows it.
            Pat {
                kind: "xai-key",
                re: Regex::new(r"\b(xai-[a-zA-Z0-9_-]{32,})").unwrap(),
                group: Some(1),
                accept: Some(key_is_random),
            },
            Pat {
                kind: "stripe-key",
                re: Regex::new(r"sk_live_[0-9a-zA-Z]{24}").unwrap(),
                group: None,
                accept: None,
            },
            Pat {
                kind: "aws-key",
                re: Regex::new(r"(?:AKIA|ASIA)[0-9A-Z]{16}").unwrap(),
                group: None,
                accept: None,
            },
            Pat {
                kind: "google-key",
                re: Regex::new(r"AIza[0-9A-Za-z\-_]{35}").unwrap(),
                group: None,
                accept: None,
            },
            Pat {
                kind: "github-token",
                re: Regex::new(r"gh[pousr]_[a-zA-Z0-9]{36,}").unwrap(),
                group: None,
                accept: None,
            },
            Pat {
                kind: "slack-token",
                re: Regex::new(r"xox[baprs]-[0-9a-zA-Z-]{10,}").unwrap(),
                group: None,
                accept: None,
            },
            Pat {
                kind: "npm-token",
                re: Regex::new(r"npm_[a-zA-Z0-9]{36}").unwrap(),
                group: None,
                accept: None,
            },
            // JSON Web Tokens: header.payload.signature, each base64url.
            Pat {
                kind: "jwt",
                re: Regex::new(
                    r"eyJ[a-zA-Z0-9_-]{10,}\.[a-zA-Z0-9_-]{10,}\.[a-zA-Z0-9_-]{10,}",
                )
                .unwrap(),
                group: None,
                accept: None,
            },
            // Authorization: Bearer <token> — redact the token only.
            Pat {
                kind: "bearer",
                re: Regex::new(r"(?i)bearer\s+([a-zA-Z0-9._~+/-]{20,}={0,2})").unwrap(),
                group: Some(1),
                accept: None,
            },
            // key = "value" / key: 'value' near a sensitive keyword — redact the value only, and
            // (0.2.5) under the bare keyword `auth` not a single plain word (a setting).
            Pat {
                kind: "assignment",
                re: Regex::new(
                    r#"(?i)(api[_-]?key|secret|password|passwd|pwd|token|authorization|auth|credential)\s*[:=]\s*["']([^"'\r\n]{8,})["']"#,
                )
                .unwrap(),
                group: Some(2),
                accept: Some(assignment_value_can_be_secret),
            },
            // NAME_API_KEY=value, "apiKey": "value", x-api-key: value - what the rule above does not
            // see (no quotes, or a quoted name).
            Pat {
                kind: "named-value",
                re: Regex::new(
                    r#"(?i)(?:api[_-]?key|access[_-]?key|token|secret)\\?["']?\s*(?::=|[:=])\s*\\?["'`]?([a-z0-9][a-z0-9._~+/=|-]{19,})(.?)"#,
                )
                .unwrap(),
                group: Some(1),
                accept: Some(named_value_is_random),
            },
        ]
    })
}

fn entropy_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?i)(?:const|let|var|set|export|define|fn|static)\s+([A-Za-z0-9_]*(?:KEY|TOKEN|SECRET|PASSWORD)[A-Za-z0-9_]*)\s*[:=]\s*["']([a-zA-Z0-9+/=_-]{20,128})["']"#,
        )
        .unwrap()
    })
}

/// Shannon entropy in bits per symbol (base 2).
fn shannon_entropy(s: &str) -> f64 {
    let mut freq: BTreeMap<char, usize> = BTreeMap::new();
    for c in s.chars() {
        *freq.entry(c).or_insert(0) += 1;
    }
    let len = s.chars().count() as f64;
    if len == 0.0 {
        return 0.0;
    }
    freq.values().fold(0.0, |acc, &n| {
        let p = n as f64 / len;
        acc - p * p.log2()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_redacted(input: &str, kind: &str, leaked: &str) {
        let r = scan(input);
        assert!(
            r.by_kind.contains_key(kind),
            "kind {kind} not found in {:?} for input {input:?}",
            r.by_kind
        );
        assert!(r.count >= 1, "count should be >=1 for {input:?}");
        assert!(
            !r.text.contains(leaked),
            "secret {leaked:?} survived in {:?}",
            r.text
        );
        assert!(r.text.contains(&format!("[REDACTED:{kind}]")));
    }

    #[test]
    fn github_token() {
        assert_redacted(
            "let t = \"ghp_123456789012345678901234567890123456\";",
            "github-token",
            "ghp_1234567890",
        );
    }

    #[test]
    fn aws_access_key() {
        assert_redacted(
            "aws = AKIAIOSFODNN7EXAMPLE",
            "aws-key",
            "AKIAIOSFODNN7EXAMPLE",
        );
    }

    #[test]
    fn openai_key() {
        assert_redacted(
            "OPENAI=sk-abcdefghijklmnopqrstuvwxyz0123456789",
            "openai-key",
            "sk-abcdefghij",
        );
        // built here, so that this file holds no line shaped like a key
        let random = "aB3-dE6_".repeat(6);
        for (prefix, kind) in [
            ("sk-proj-", "openai-key"),
            ("sk-svcacct-", "openai-key"),
            ("sk-admin-", "openai-key"),
            ("sk-ant-api03-", "anthropic-key"),
        ] {
            assert_redacted(&format!("it failed with {prefix}{random}"), kind, &random);
        }
        // words that only begin like a key stay
        assert_eq!(redact("sk-projection-is-a-word sk-ant-hill a-task-project-with-a-rather-long-name the-task-proj-with-a-rather-long-name").1, 0);
    }

    #[test]
    fn openrouter_key() {
        assert_redacted(
            "key=sk-or-v1-0123456789abcdef0123456789abcdef",
            "openrouter-key",
            "sk-or-v1-0123",
        );
    }

    #[test]
    fn google_key() {
        assert_redacted(
            "g = AIzaSyA1234567890abcdefghijklmnopqrstuvw",
            "google-key",
            "AIzaSyA1234567890",
        );
    }

    #[test]
    fn jwt_token() {
        assert_redacted(
            "auth eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N",
            "jwt",
            "eyJhbGciOiJIUzI1NiI",
        );
    }

    #[test]
    fn bearer_header() {
        assert_redacted(
            "Authorization: Bearer abcdefghijklmnopqrstuvwxyz012345",
            "bearer",
            "abcdefghijklmnopqrstuvwxyz012345",
        );
    }

    #[test]
    fn private_key_block() {
        assert_redacted(
            "-----BEGIN OPENSSH PRIVATE KEY-----\nbody\n",
            "private-key",
            "BEGIN OPENSSH PRIVATE KEY",
        );
    }

    #[test]
    fn keyword_assignment() {
        assert_redacted(
            "password = \"hunter2hunter2hunter2\"",
            "assignment",
            "hunter2hunter2hunter2",
        );
    }

    #[test]
    fn high_entropy_literal() {
        // A KEY-shaped name (not api_key/secret/...) so the assignment rule does not fire first.
        assert_redacted(
            "const DEPLOY_KEY = \"jK8vLp3sN9qW2zX5mC4bY7hF1gR0tD6\";",
            "high-entropy",
            "jK8vLp3sN9qW2zX5mC4bY7hF1gR0tD6",
        );
    }

    #[test]
    fn clean_code_is_untouched() {
        let src = "fn hello() { println!(\"hi\"); }\nlet x = 3 + 4;\n";
        let (out, n) = redact(src);
        assert_eq!(n, 0);
        assert_eq!(out, src);
    }

    // (0.2.5, F46-2/F45-1) A setting is not a secret: one single word of letters under the BARE
    // keyword `auth`, and only there (the test-fixture line that refused three `c3 finish` commits
    // on 2026-11-22/23 among them).
    #[test]
    fn a_plain_word_under_the_bare_auth_is_not_taken_for_a_secret() {
        for clean in [
            "m.entry.auth = \"endpoint\".into();",
            "auth = \"endpoint\"",
            "auth: \"subscription\"",
            "auth = 'Subscription'",
            "\"auth\": \"OAUTHFLOW\"",
            "oauth = \"implicitflow\"",
        ] {
            let r = scan(clean);
            assert_eq!(r.count, 0, "{clean:?} was redacted: {:?}", r.text);
            assert_eq!(r.text, clean);
        }
    }

    // (0.2.5, F46-2/F45-1) Under every keyword but the bare `auth` a value of 8 or more characters
    // is a secret, a plain word too; under `auth` every value that is not one plain word is one (a
    // passphrase with spaces, a digit string, a key-shaped value, a long run of letters).
    #[test]
    fn values_that_can_be_secrets_are_still_redacted() {
        for (line, leaked) in [
            ("password = \"hunterhunterhunter\"", "hunterhunterhunter"),
            ("password = \"troubadour\"", "troubadour"),
            ("password = \"correct horse\"", "correct horse"),
            (
                "auth = \"correct horse battery staple\"",
                "correct horse battery staple",
            ),
            ("auth = \"12345678901234567890\"", "12345678901234567890"),
            ("auth = \"short-mode-1\"", "short-mode-1"),
            ("auth = \"Xk9fLq2mZp7RtW3vBn8Y\"", "Xk9fLq2mZp7RtW3vBn8Y"),
            ("auth: 'a1b2c3d4e5f6a7b8c9d0'", "a1b2c3d4e5f6a7b8c9d0"),
            (
                "auth = \"qwertyuiopasdfghjklzxcvbnm\"",
                "qwertyuiopasdfghjklzxcvbnm",
            ),
            ("api_key = \"placeholder\"", "placeholder"),
            ("api_key = \"PlaceHolder\"", "PlaceHolder"),
            ("token: \"Unlimited\"", "Unlimited"),
            ("token = \"ghp_shortfixture42\"", "ghp_shortfixture42"),
            ("auth_token = \"endpoint-42\"", "endpoint-42"),
            ("client_secret = \"endpoints\"", "endpoints"),
            ("credential: \"subscription\"", "subscription"),
            ("passwd = 'Sunflower'", "Sunflower"),
            ("pwd = 'hunter22'", "hunter22"),
            (
                "authorization: \"Basic dXNlcjpwYXNzd29yZA==\"",
                "dXNlcjpwYXNzd29yZA==",
            ),
        ] {
            assert_redacted(line, "assignment", leaked);
        }
        assert_redacted(
            "token = \"ghp_123456789012345678901234567890123456\"",
            "github-token",
            "ghp_1234567890",
        );
    }

    // (R7a) A value that is C3's own redaction marker is never a secret, under any keyword: a
    // saved `--diff` patch holds such lines, and redacting twice changes nothing.
    #[test]
    fn a_redaction_marker_is_never_taken_for_a_secret() {
        for clean in [
            "auth = \"[REDACTED:assignment]\"",
            "pwd = '[REDACTED:assignment]'",
            "password = \"[REDACTED:assignment]\"",
            "api_key = \"[REDACTED:openai-key]\"",
            "token: '[REDACTED:github-token]'",
            "secret = \"[REDACTED:high-entropy]\"",
        ] {
            let r = scan(clean);
            assert_eq!(r.count, 0, "{clean:?} was redacted: {:?}", r.text);
            assert_eq!(r.text, clean);
        }
        let src = "password = \"hunterhunterhunter\"\nauth = \"correct horse battery staple\"\n\
                   api_key = \"sk-abcdefghijklmnopqrstuvwxyz0123456789\"\n";
        let once = scan(src);
        assert_eq!(once.count, 3, "{:?}", once.text);
        let twice = scan(&once.text);
        assert_eq!(twice.count, 0, "{:?}", twice.text);
        assert_eq!(twice.text, once.text);
    }

    /// Text that looks random, of the length asked for; built here, so that this file holds no line
    /// shaped like a key.
    fn random(alphabet: &str, len: usize) -> String {
        let a: Vec<char> = alphabet.chars().collect();
        (0..len).map(|i| a[(i * 7 + i / 5) % a.len()]).collect()
    }

    const HEX: &str = "0123456789abcdef";
    const ALNUM: &str = "aB3dE6gH9jK2mN5pQ8rS1tU4vW7xY0z";

    #[test]
    fn keys_with_a_prefix_of_their_own() {
        for (prefix, kind) in [
            ("sk-sp-", "sk-key"),
            ("sk-ws-", "sk-key"),
            ("xai-", "xai-key"),
        ] {
            let key = format!("{prefix}{}", random(ALNUM, 60));
            assert_redacted(&format!("it failed with {key}, twice"), kind, &key);
        }
        for clean in [
            "the crate xai-grok-workspace-permissions-and-sessions-of-2026",
            "a sk-learn-style-estimator-with-a-long-name and task-sp-with-a-rather-long-name-too",
        ] {
            assert_eq!(redact(clean), (clean.to_string(), 0));
        }
    }

    /// Mistral (32 letters and digits), Z.ai (hex, a dot, letters and digits) and the others without a
    /// form of their own are known by the name before the value.
    #[test]
    fn a_key_without_a_form_is_known_by_its_name() {
        let plain = random(ALNUM, 32);
        let hex = random(HEX, 32);
        let dotted = format!("{hex}.{}", random(ALNUM, 16));
        let piped = format!(
            "{}|{}|{}",
            "LLM",
            random("0123456789", 15),
            random(ALNUM, 27)
        );
        for value in [&plain, &hex, &dotted, &piped] {
            for line in [
                format!("MISTRAL_API_KEY={value}"),
                format!("export ZAI_API_KEY={value} && run"),
                format!("$env:XAI_API_KEY = {value}"),
                format!("  \"apiKey\": \"{value}\","),
                format!(r#"{{\"api_key\":\"{value}\"}}"#),
                format!("x-api-key: {value}"),
                format!("curl -H 'X-Api-Key: {value}' https://example.org"),
                format!("GH_TOKEN: {value}"),
                format!("CLIENT_SECRET={value}"),
                format!("aws_secret_access_key = {value}"),
            ] {
                assert_redacted(&line, "named-value", value);
                let once = redact(&line).0;
                assert_eq!(redact(&once), (once.clone(), 0));
            }
        }
    }

    #[test]
    fn what_only_stands_near_a_key_name_stays() {
        let hash = random(HEX, 40);
        let sha256 = random(HEX, 64);
        let uuid = format!(
            "{}-{}-{}-{}-{}",
            random(HEX, 8),
            random(HEX, 4),
            random(HEX, 4),
            random(HEX, 4),
            random(HEX, 12)
        );
        for clean in [
            format!("commit {hash}"),
            format!("sha256: {sha256}"),
            format!("token_sha256 = {sha256}"),
            format!("id: {uuid}"),
            format!("tokens: {hash}"),
            format!("if token == {hash}"),
        ] {
            assert_eq!(redact(&clean), (clean.clone(), 0));
        }
        for clean in [
            "MISTRAL_API_KEY=$MISTRAL_API_KEY_OF_2026_FOR_TESTS",
            "MISTRAL_API_KEY=${MISTRAL_KEY_1234567890}",
            "export ZAI_API_KEY=<your key of the plan 2026>",
            "ZAI_API_KEY=your-api-key-1234567890abcdef",
            "env_key = \"KIMI_API_KEY\"",
            "\"env_key\": \"KIMI_API_KEY_OF_THE_SECOND_PLAN\"",
            "ZAI_API_KEY=/home/someone/keys/zai-2026.txt",
            "ZAI_API_KEY=~/keys/plan2/zai_api_key.txt",
            "let token = resolve_token_v2_for_plan3a4b(entry);",
            "token: sha256digest0123456789ab::Digest,",
            "api_key: entry.endpoint.env_key.clone(),",
            "max_token=100000000000000000000000",
            "XAI_API_KEY=00000000000000000000000000000a",
        ] {
            assert_eq!(redact(clean), (clean.to_string(), 0));
        }
    }

    /// The accepted price of the named value rule: hiding too much is the safe side.
    #[test]
    fn a_digest_or_a_relative_path_right_after_a_key_name_is_redacted() {
        for value in [
            random(HEX, 64),
            "assets/shot-20260228-abcd1234.png".to_string(),
            "buildToken2026010112".to_string(),
        ] {
            assert_redacted(&format!("token: {value}"), "named-value", &value);
            assert_redacted(&format!("secret: {value};"), "named-value", &value);
        }
    }

    /// Prints what the scan finds in this repository's tracked files: `cargo test -p c3 --lib
    /// what_the_scan_finds -- --ignored --nocapture`. For a change of the rules; asserts nothing.
    #[test]
    #[ignore = "a report, not a check"]
    fn what_the_scan_finds_in_this_repository() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let listed = std::process::Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["ls-files", "-z"])
            .output()
            .unwrap();
        for file in String::from_utf8_lossy(&listed.stdout).split('\0') {
            let Ok(text) = std::fs::read_to_string(root.join(file)) else {
                continue;
            };
            for (n, line) in text.lines().enumerate() {
                let r = scan(line);
                if r.count > 0 {
                    println!("{file}:{}: {:?}", n + 1, r.by_kind);
                }
            }
        }
    }

    /// (0.4.0) A key without a form of its own (Mistral) is known by its value wherever it stands -
    /// bare, behind JSON escapes, in the middle of a word - and the text says which variable it was.
    #[test]
    fn a_key_of_the_roster_is_known_by_its_value() {
        let key = random(ALNUM, 32);
        install_for_this_test(
            &[("MISTRAL_API_KEY", &key), ("SHORT_KEY", "abcdefgh1234567")],
            "",
        );
        let escaped: String = key.bytes().map(|b| format!("\\u{b:04x}")).collect();
        for text in [
            format!("it said {key} twice {key}"),
            format!("x{key}x"),
            format!(r#"{{"t":"{escaped}"}}"#),
        ] {
            let r = scan(&text);
            assert!(r.text.contains("<redacted:MISTRAL_API_KEY>"), "{}", r.text);
            assert!(!r.text.contains(&key) && !r.text.contains(&escaped));
            assert!(r.by_kind.contains_key("MISTRAL_API_KEY"), "{:?}", r.by_kind);
            assert_eq!(redact(&r.text).1, 0, "twice changes nothing");
        }
        // a value short enough to be a word is not looked for
        assert_eq!(redact("abcdefgh1234567").1, 0);
        // a marker is no secret under any name
        assert_eq!(redact("password = \"<redacted:MISTRAL_API_KEY>\"").1, 0);
    }

    #[test]
    fn project_patterns_are_redacted_and_never_their_own_marker() {
        install_for_this_test(
            &[],
            "# licence tokens\n\nxlt_[0-9a-f]{16,}\n(?i)project|REDACTED\n",
        );
        let r = scan("token xlt_0123456789abcdef and a Project");
        assert_eq!(r.text, "token [REDACTED:project] and a [REDACTED:project]");
        assert_eq!(redact(&r.text).1, 0);
        assert_eq!(key_in("xlt_0123456789abcdef").as_deref(), Some("project"));
    }

    #[test]
    fn a_bad_pattern_is_named_by_its_line_and_never_by_its_text() {
        for (text, line) in [
            ("ok[0-9]+\n# c\nxlt_secret(\n", 3),
            ("a*\n", 1),
            ("\u{feff}[z\n", 1),
        ] {
            let (n, why) = parse_patterns(text).unwrap_err();
            assert_eq!(n, line, "{text:?}");
            assert!(!why.contains("xlt_secret"), "{why}");
        }
    }

    #[test]
    fn mimo_plan_keys() {
        for prefix in ["tp-", "ttp-"] {
            let key = format!("{prefix}{}", random(ALNUM, 40));
            assert_redacted(&format!("with {key}, twice"), "mimo-key", &key);
        }
        for clean in [
            "tp-link-archer-settings-of-the-router",
            "tp-a1b2c3d4",
            "http-status-codes-of-the-server-2026",
        ] {
            assert_eq!(redact(clean), (clean.to_string(), 0));
        }
    }

    /// (0.4.0) The body of a private key goes with its BEGIN line, also cut, escaped or numbered.
    #[test]
    fn a_private_key_block_is_redacted_whole() {
        let line = random(ALNUM, 64);
        let last = random(ALNUM, 30);
        let (b, e) = (
            "-----BEGIN RSA PRIVATE KEY-----",
            "-----END RSA PRIVATE KEY-----",
        );
        for (text, rest) in [
            (
                format!("a\n{b}\n{line}\n{line}\n{last}\n{e}\nz"),
                "a\n[REDACTED:private-key]\nz",
            ),
            (
                format!("{b}\\n{line}\\n{last}\\n{e}\\nz"),
                "[REDACTED:private-key]\\nz",
            ),
            (
                format!("{b}\nProc-Type: 4,ENCRYPTED\n\n{line}\n{e}"),
                "[REDACTED:private-key]",
            ),
            (
                format!("1\t{b}\n2\t{line}\n3\t{line}"),
                "1\t[REDACTED:private-key]",
            ),
            (format!("+{b}\n+{line}\n+{line}"), "+[REDACTED:private-key]"),
        ] {
            assert_eq!(redact(&text), (rest.to_string(), 1));
        }
        // a mention keeps the text after it
        let mention = format!("a line `{b}` begins a key. Later: {e}");
        assert!(redact(&mention)
            .0
            .ends_with("begins a key. Later: -----END RSA PRIVATE KEY-----"));
    }

    #[test]
    fn count_sums_kinds() {
        let src = "AKIAIOSFODNN7EXAMPLE and ghp_123456789012345678901234567890123456";
        let r = scan(src);
        assert_eq!(r.count, 2);
        assert_eq!(r.by_kind.len(), 2);
    }
}
