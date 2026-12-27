//! Section 8: the canonical texts of replies, findings and events, from the RAW JSON values of the two record
//! files - never from `ReplyRecord` or `Finding`, which trim, coerce and default (K10).
//!
//! - `F(x)` = the length of x in bytes as 8 bytes, big-endian, then the bytes of x; `B(c)` =
//!   `F("1")` when c holds, else `F("0")`.
//! - A member that is missing or null is the empty string; "has" means present and not null.
//! - A string is trimmed of Unicode White_Space at both ends (Rust's `str::trim`); an integer - a
//!   JSON number spelled with digits only, at most 2^64-1 - is its decimal; any other JSON type is
//!   empty: `3.0`, `1e2`, `-0`, a larger number, a negative, a fraction, a boolean, an array, an
//!   object (ruling R20, made exact). A parent that should be an object and is not: its members
//!   are absent; a slot that should be a list and is not: the empty list.
//!
//! Ruling R25: which records belong together (eligibility, the grouping, the order, which finding
//! an id names, the links) is stage 1's reading; what is digested is this text of the raw values.
//! Where the two read one member differently, each keeps its own. The case digest is not here: it
//! is stage 1's `content_digest` of the key it grouped the case by (ruling R34).

use serde_json::Value;

/// `F(x)`.
pub fn f(out: &mut Vec<u8>, x: &str) {
    out.extend_from_slice(&(x.len() as u64).to_be_bytes());
    out.extend_from_slice(x.as_bytes());
}

/// `B(c)`.
pub fn b(out: &mut Vec<u8>, c: bool) {
    f(out, if c { "1" } else { "0" });
}

/// A member as section 8 reads it (ruling R20): a string trimmed; an integer (`serde_json` holds a
/// number spelled with digits only and at most 2^64-1 as a `u64`; `3.0`, `1e2`, `-0` and anything
/// larger as a float, a negative as an `i64`) its decimal; anything else, and a missing member,
/// empty.
pub fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.as_u64().map(|u| u.to_string()).unwrap_or_default(),
        _ => String::new(),
    }
}

/// "has": present and not null.
pub fn has(v: Option<&Value>) -> bool {
    !matches!(v, None | Some(Value::Null))
}

/// The member `path` (`a.b`) of a JSON value; `None` when a step is missing or not an object.
fn at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(v, |cur, k| cur.get(*k))
}

/// The `model` of section 8: the first that is not empty of `engine_run.model_resolved`,
/// `reviewer.model`, `model`, each read as section 8 reads it. (Stage 1's `reply_model` reads
/// strings only; R25: each keeps its own reading. The votes use this one for E8's player keys and
/// E9's names.)
pub fn model(entry: &Value) -> String {
    [
        &["engine_run", "model_resolved"][..],
        &["reviewer", "model"][..],
        &["model"][..],
    ]
    .iter()
    .map(|p| text(at(entry, p)))
    .find(|m| !m.is_empty())
    .unwrap_or_default()
}

/// `marked`: the entry's `"arena"`, read as section 8 reads a string, equals `mark` byte for byte
/// (ruling R6: no case folding).
pub fn marked(entry: &Value, mark: &str) -> bool {
    text(entry.get("arena")) == mark
}

/// The canonical text of a reply: `F("reply") F(consult_id) F(n) F(reviewer.provider) F(model)
/// F(coordinator.provider) F(coordinator.model) F(coordinator.engine) F(coordinator.host)
/// F(coordinator.source) F(ids) B(marked)`. `ids` = `finding_ids`, empty ones dropped, joined by
/// one line feed, in the entry's order. `mark` is the mark of the key that makes the token for this
/// entry's `consult_id` ([`crate::words::Key::mark`]).
pub fn reply_text(entry: &Value, mark: &str) -> Vec<u8> {
    let s = |p: &[&str]| text(at(entry, p));
    let ids: Vec<String> = match entry.get("finding_ids") {
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| text(Some(x)))
            .filter(|x| !x.is_empty())
            .collect(),
        _ => Vec::new(),
    };
    let mut out = Vec::new();
    f(&mut out, "reply");
    f(&mut out, &s(&["consult_id"]));
    f(&mut out, &s(&["n"]));
    f(&mut out, &s(&["reviewer", "provider"]));
    f(&mut out, &model(entry));
    for m in ["provider", "model", "engine", "host", "source"] {
        f(&mut out, &s(&["coordinator", m]));
    }
    f(&mut out, &ids.join("\n"));
    b(&mut out, marked(entry, mark));
    out
}

/// The canonical text of a finding: `F("finding") F(id) F(severity)` - its own stored `severity`,
/// the reviewer's claim.
pub fn finding_text(finding: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    f(&mut out, "finding");
    f(&mut out, &text(finding.get("id")));
    f(&mut out, &text(finding.get("severity")));
    out
}

/// The canonical texts of a finding's events, in history order: `F("event") F(finding id) F(when)
/// F(status) F(by) B(has by_model) F(by_model) B(has severity) F(severity) B(has same_as)
/// F(same_as) B(evidence is not blank) F(k)`, `k` = the number of earlier events of that finding
/// with the same members up to here. `status` is spelled as the file spells it (trimmed). A
/// `history` that is not an array has no events. Each text comes with its `k`.
pub fn event_texts(finding: &Value) -> Vec<(usize, Vec<u8>)> {
    let id = text(finding.get("id"));
    let Some(Value::Array(history)) = finding.get("history") else {
        return Vec::new();
    };
    let mut before: Vec<Vec<u8>> = Vec::new();
    let mut out = Vec::new();
    for e in history {
        let mut m = Vec::new();
        f(&mut m, "event");
        f(&mut m, &id);
        f(&mut m, &text(e.get("when")));
        f(&mut m, &text(e.get("status")));
        f(&mut m, &text(e.get("by")));
        for member in ["by_model", "severity", "same_as"] {
            b(&mut m, has(e.get(member)));
            f(&mut m, &text(e.get(member)));
        }
        b(&mut m, !text(e.get("evidence")).is_empty());
        let k = before.iter().filter(|x| **x == m).count();
        before.push(m.clone());
        f(&mut m, &k.to_string());
        out.push((k, m));
    }
    out
}

/// Whether an event was written by the coordinator (section 1, "decided"): its `by`, read as
/// section 8 reads a string, is `coordinator`.
pub fn by_coordinator(event: &Value) -> bool {
    text(event.get("by")) == "coordinator"
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // R20, made exact: "An integer is a JSON number spelled with digits only whose value is at most
    // 2^64-1: its decimal. `3.0`, `1e2`, `-0`, a larger one, a negative, a fraction: empty."
    #[test]
    fn r20_numbers_as_spelled_in_the_file() {
        let read = |spelled: &str| text(Some(&serde_json::from_str::<Value>(spelled).unwrap()));
        assert_eq!(read("0"), "0");
        assert_eq!(read("7"), "7");
        assert_eq!(read("18446744073709551615"), "18446744073709551615");
        for empty in [
            "18446744073709551616",
            "3.0",
            "1e2",
            "1E2",
            "-0",
            "-7",
            "0.5",
            "true",
            "null",
            "[1]",
            "{}",
        ] {
            assert_eq!(read(empty), "", "{empty}");
        }
        assert_eq!(read("\" a\\u3000\""), "a");
        // a parent that is not an object: its members are absent
        assert_eq!(
            model(&json!({"engine_run": 5, "reviewer": [1], "model": " m "})),
            "m"
        );
        assert_eq!(
            model(&json!({"engine_run": {"model_resolved": 7}, "model": "m"})),
            "7"
        );
    }

    // R20: unexpected JSON types in the canonical text
    #[test]
    fn members_read_as_ruling_r20_says() {
        let e = json!({"consult_id": 5, "n": -1, "reviewer": {"provider": true, "model": [1]},
            "model": " m ", "coordinator": {"provider": null, "model": 2.5, "engine": {}},
            "finding_ids": [" a ", 3, -3, "", null, "b"]});
        let mut want = Vec::new();
        for x in [
            "reply", "5", "", "", "m", "", "", "", "", "", "a\n3\nb", "0",
        ] {
            f(&mut want, x);
        }
        assert_eq!(reply_text(&e, "x"), want);
        let fd = json!({"id": " F01-1 ", "severity": 7, "history": [
            {"when": 1, "status": " proposed ", "by": "coordinator", "by_model": null,
             "severity": false, "same_as": "", "evidence": "\u{3000}"}]});
        let mut want = Vec::new();
        for x in [
            "event",
            "F01-1",
            "1",
            "proposed",
            "coordinator",
            "0",
            "",
            "1",
            "",
            "1",
            "",
            "0",
            "0",
        ] {
            f(&mut want, x);
        }
        assert_eq!(event_texts(&fd), [(0, want)]);
        let mut want = Vec::new();
        for x in ["finding", "F01-1", "7"] {
            f(&mut want, x);
        }
        assert_eq!(finding_text(&fd), want);
        assert!(event_texts(&json!({"id": "x", "history": {}})).is_empty());
    }
}
