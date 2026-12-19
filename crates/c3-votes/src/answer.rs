//! The answers of section 7: building them (hub side), and reading them (client side) -
//! "confirmed" per kind of request, the class of every other answer, and the delay of a `429`.

use crate::code::Code;
use crate::json::{self, Value};
use crate::limits::{Limits, RETRY_AFTER_FALLBACK, RETRY_AFTER_MAX};
use crate::merge::CaseAnswer;
use crate::payload::RequestKind;
use crate::request::{Name, Refusal, RefusalReason};

/// The `state` of a `link_status` answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkState {
    /// The attempt with that nonce is pending and in time.
    Pending,
    /// The voter is confirmed with that nonce.
    Confirmed,
    /// Anything else: replaced, unlinked, run out, or never there.
    Gone,
}

impl LinkState {
    /// The word on the wire.
    pub fn as_str(&self) -> &'static str {
        match self {
            LinkState::Pending => "pending",
            LinkState::Confirmed => "confirmed",
            LinkState::Gone => "gone",
        }
    }

    /// The value of a word on the wire; `None` for any other text.
    pub fn from_wire(word: &str) -> Option<LinkState> {
        Some(match word {
            "pending" => LinkState::Pending,
            "confirmed" => LinkState::Confirmed,
            "gone" => LinkState::Gone,
            _ => return None,
        })
    }
}

/// An answer of the hub as it goes out: status, body, and the `Retry-After` of a `429`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The HTTP status.
    pub status: u16,
    /// The body. A `200` has a JSON object as its body; the bodies of other statuses are not
    /// read by C3 (they carry `ok:false` and a reason name, for people).
    pub body: Vec<u8>,
    /// `Retry-After: <seconds>` - set on every `429` and on nothing else.
    pub retry_after: Option<u64>,
}

fn ok_head(name: &Name) -> String {
    format!("{{\"ok\":true,\"ack\":\"{}\"", name.to_hex())
}

impl Answer {
    fn ok(mut body: String) -> Answer {
        body.push('}');
        Answer {
            status: 200,
            body: body.into_bytes(),
            retry_after: None,
        }
    }

    /// `200` to a case message: `ok`, `ack`, `state`.
    pub fn case(name: &Name, state: CaseAnswer) -> Answer {
        Answer::ok(format!(
            "{},\"state\":\"{}\"",
            ok_head(name),
            state.as_str()
        ))
    }

    /// `200` to `forget`: `ok`, `ack`, `deleted`.
    pub fn forget(name: &Name, deleted: u64) -> Answer {
        Answer::ok(format!("{},\"deleted\":{deleted}", ok_head(name)))
    }

    /// `200` to `link`: `ok`, `ack`, `code`, `url`, `expires_in`. A plain writer: it writes the
    /// value it is given. The hub's rows only give the time left of an attempt in time (ruling
    /// R3, revised: 1 to the lifetime), so they never build an answer C3 does not confirm; the
    /// reader ([`confirmed`]) keeps refusing 0 and more than the lifetime.
    pub fn link(name: &Name, code: &Code, url: &str, expires_in: u64) -> Answer {
        let mut s = ok_head(name);
        s.push_str(",\"code\":\"");
        s.push_str(&code.written());
        s.push_str("\",\"url\":");
        json::write_string(&mut s, url);
        s.push_str(&format!(",\"expires_in\":{expires_in}"));
        Answer::ok(s)
    }

    /// `200` to `link_status`: `ok`, `ack`, `state`.
    pub fn link_status(name: &Name, state: LinkState) -> Answer {
        Answer::ok(format!(
            "{},\"state\":\"{}\"",
            ok_head(name),
            state.as_str()
        ))
    }

    /// `200` to `unlink` (and to `unlink` of an unknown voter): `ok`, `ack`.
    pub fn unlink(name: &Name) -> Answer {
        Answer::ok(ok_head(name))
    }

    /// A status other than `200`: `{"ok":false,"error":"<a fixed word>"}` (ruling R9). The word
    /// comes from the fixed set [`ErrorWord`] and carries nothing of the request.
    pub fn status(status: u16, word: ErrorWord) -> Answer {
        let mut s = String::from("{\"ok\":false,\"error\":");
        json::write_string(&mut s, word.as_str());
        s.push('}');
        Answer {
            status,
            body: s.into_bytes(),
            retry_after: None,
        }
    }

    /// `429` with `Retry-After: <seconds>` - the new-voter cap, or the hub's rate limit per
    /// address (section 6: "it keeps nothing for that").
    pub fn too_many(retry_after: u64) -> Answer {
        let mut a = Answer::status(429, ErrorWord::TooMany);
        a.retry_after = Some(retry_after);
        a
    }

    /// The answer of a refusal of section 7's checks (413, 400, 401).
    pub fn refusal(r: &Refusal) -> Answer {
        Answer::status(r.status, reason_name(&r.reason))
    }
}

fn reason_name(r: &RefusalReason) -> ErrorWord {
    match r {
        RefusalReason::TooLong => ErrorWord::TooLong,
        RefusalReason::NotJson(_) => ErrorWord::NotJson,
        RefusalReason::MemberTwice(_) => ErrorWord::MemberTwice,
        RefusalReason::WrongMembers => ErrorWord::WrongMembers,
        RefusalReason::MemberNotString(_) => ErrorWord::MemberNotString,
        RefusalReason::KeyNotHex => ErrorWord::KeyNotHex,
        RefusalReason::SigNotHex => ErrorWord::SigNotHex,
        RefusalReason::BadSignature => ErrorWord::BadSignature,
        RefusalReason::Payload(_) => ErrorWord::BadPayload,
        RefusalReason::RulesNotAccepted(_) => ErrorWord::RulesNotAccepted,
    }
}

/// The fixed set of words in the body of an answer other than `200` (ruling R9:
/// `{"ok":false,"error":"<a fixed word>"}`). None of them carries anything of the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorWord {
    /// `413`: the body is longer than the limit.
    TooLong,
    /// `400`: the body is not a JSON object.
    NotJson,
    /// `400`: a member name occurs twice (E11).
    MemberTwice,
    /// `400`: not exactly the members `key`, `payload`, `sig`.
    WrongMembers,
    /// `400`: a member is not a string.
    MemberNotString,
    /// `401`: `key` is not 64 lowercase hex digits.
    KeyNotHex,
    /// `401`: `sig` is not 128 lowercase hex digits.
    SigNotHex,
    /// `401`: the signature does not verify.
    BadSignature,
    /// `400`: the payload is not one of the six templates.
    BadPayload,
    /// `400`: the hub does not accept the rules number.
    RulesNotAccepted,
    /// `429`: the cap of new voters or the rate limit per address.
    TooMany,
    /// `410`: the voter id is retired.
    Retired,
    /// `404`: the hub has no account secret (E4).
    NoAccountSecret,
    /// `403`: the cap of stored cases.
    CaseCap,
    /// `409`: the voter id is already linked.
    Confirmed,
    /// Never sent: the placeholder of a hub step before its row sets the answer.
    Internal,
}

impl ErrorWord {
    /// The word as it stands in the body.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorWord::TooLong => "too_long",
            ErrorWord::NotJson => "not_json",
            ErrorWord::MemberTwice => "member_twice",
            ErrorWord::WrongMembers => "wrong_members",
            ErrorWord::MemberNotString => "member_not_string",
            ErrorWord::KeyNotHex => "key_not_hex",
            ErrorWord::SigNotHex => "sig_not_hex",
            ErrorWord::BadSignature => "bad_signature",
            ErrorWord::BadPayload => "bad_payload",
            ErrorWord::RulesNotAccepted => "rules_not_accepted",
            ErrorWord::TooMany => "too_many",
            ErrorWord::Retired => "retired",
            ErrorWord::NoAccountSecret => "no_account_secret",
            ErrorWord::CaseCap => "case_cap",
            ErrorWord::Confirmed => "confirmed",
            ErrorWord::Internal => "internal",
        }
    }
}

/// What a confirmed answer says, by the kind of request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirmed {
    /// A case message: `state`.
    Case(CaseAnswer),
    /// `forget`: `deleted`.
    Forget {
        /// The number of cases removed.
        deleted: u64,
    },
    /// `link`: `code`, `url`, `expires_in`.
    Link {
        /// The code.
        code: Code,
        /// The hub's page where a signed-in GitHub account types the code.
        url: String,
        /// Seconds left, 1 to the code's lifetime.
        expires_in: u64,
    },
    /// `link_status`: `state`.
    LinkStatus(LinkState),
    /// `unlink`: nothing more.
    Unlink,
}

/// Reads an integer as section 7 writes one: `0`, or a digit `1`-`9` followed by digits; no
/// sign, no leading zero, no fraction, no exponent; at most `u64::MAX`.
///
/// Ruling R4: in an answer an integer is a JSON number written as in a payload - digits, no
/// sign, fraction, exponent or leading zero, at most 2^64-1; any other spelling is not
/// confirmed. (`Retry-After` is read by [`retry_after_delay`], with its own rule.)
///
/// Ruling R9: the payload's rules number `<N>` above 2^64-1 is refused as malformed (`400`,
/// [`crate::PayloadError::IntegerTooLarge`]), not as a number the hub does not accept.
pub fn wire_int(text: &[u8]) -> Option<u64> {
    let (first, _) = text.split_first()?;
    if *first == b'0' {
        return if text.len() == 1 { Some(0) } else { None };
    }
    let mut v: u64 = 0;
    for &d in text {
        if !d.is_ascii_digit() {
            return None;
        }
        v = v.checked_mul(10)?.checked_add(u64::from(d - b'0'))?;
    }
    Some(v)
}

/// Whether a `200` answer to a request of `kind` named `sent` is **confirmed** (section 7): the
/// body is a JSON object, no member name occurs twice after decoding ((E11)), `ok` is `true`,
/// `ack` is the name of what was sent, and the members of the kind hold. Other members are
/// ignored. Any other status: `None`.
///
/// Ruling R7: for (E11) "an object in which a member name occurs twice, after decoding, is not
/// confirmed" only the answer object's own member names count (ignored members included); what
/// stands inside a member that is ignored is not looked at.
pub fn confirmed(
    kind: RequestKind,
    sent: &Name,
    status: u16,
    body: &[u8],
    limits: &Limits,
) -> Option<Confirmed> {
    if status != 200 {
        return None;
    }
    let members = json::object_members(body).ok()?;
    let mut names: Vec<&str> = Vec::with_capacity(members.len());
    for (n, _) in &members {
        if names.contains(&n.as_str()) {
            return None;
        }
        names.push(n);
    }
    let get = |name: &str| members.iter().find(|(n, _)| n == name).map(|(_, v)| v);
    let string = |name: &str| match get(name) {
        Some(Value::Str(s)) => Some(s.as_str()),
        _ => None,
    };
    let integer = |name: &str| match get(name) {
        Some(Value::Num(raw)) => wire_int(raw.as_bytes()),
        _ => None,
    };
    if get("ok") != Some(&Value::True) {
        return None;
    }
    if string("ack")? != sent.to_hex() {
        return None;
    }
    Some(match kind {
        RequestKind::Case => Confirmed::Case(CaseAnswer::from_wire(string("state")?)?),
        RequestKind::Forget => Confirmed::Forget {
            deleted: integer("deleted")?,
        },
        RequestKind::Link => {
            let code = Code::parse_written(string("code")?)?;
            let url = string("url")?.to_owned();
            let expires_in = integer("expires_in")?;
            if !(1..=limits.code_lifetime).contains(&expires_in) {
                return None;
            }
            Confirmed::Link {
                code,
                url,
                expires_in,
            }
        }
        RequestKind::LinkStatus => Confirmed::LinkStatus(LinkState::from_wire(string("state")?)?),
        RequestKind::Unlink => Confirmed::Unlink,
    })
}

/// The row of section 7's table an answer falls in. What C3 then does is the client's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnswerClass {
    /// A confirmed `200`.
    Confirmed(Confirmed),
    /// `410`.
    Gone,
    /// `400`, `401`, `403`, `413`: refused for good.
    RefusedForGood(u16),
    /// `409`.
    Conflict,
    /// `404`.
    NotFound,
    /// `429`, with the delay read from `Retry-After`.
    TooMany {
        /// Seconds.
        delay: u64,
    },
    /// Anything else: another status, no answer, a `200` that is not confirmed.
    Other,
}

/// Sorts an answer (`status` `None`: no answer came) into the rows of section 7's table.
/// `retry_after` is the value of the `Retry-After` header, if there is one.
pub fn classify(
    kind: RequestKind,
    sent: &Name,
    status: Option<u16>,
    body: &[u8],
    retry_after: Option<&[u8]>,
    limits: &Limits,
) -> AnswerClass {
    match status {
        Some(200) => match confirmed(kind, sent, 200, body, limits) {
            Some(c) => AnswerClass::Confirmed(c),
            None => AnswerClass::Other,
        },
        Some(410) => AnswerClass::Gone,
        Some(s @ (400 | 401 | 403 | 413)) => AnswerClass::RefusedForGood(s),
        Some(409) => AnswerClass::Conflict,
        Some(404) => AnswerClass::NotFound,
        Some(429) => AnswerClass::TooMany {
            delay: retry_after_delay(retry_after),
        },
        _ => AnswerClass::Other,
    }
}

/// The delay C3 takes from a `429`'s `Retry-After` (section 7): the value when it is an integer
/// from 0 to 86400; 3600 seconds in every other case (no such header, a date, anything else).
///
/// Ruling R4: spaces and tabs at both ends are removed; then digits only (leading zeros
/// allowed), value 0 to 86400; anything else - empty, a sign, a fraction, a date, more than one
/// value - gives 3600.
pub fn retry_after_delay(value: Option<&[u8]>) -> u64 {
    let Some(v) = value else {
        return RETRY_AFTER_FALLBACK;
    };
    let start = v
        .iter()
        .position(|b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(v.len());
    let end = v
        .iter()
        .rposition(|b| !matches!(b, b' ' | b'\t'))
        .map_or(start, |i| i + 1);
    let digits = v.get(start..end).unwrap_or(&[]);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return RETRY_AFTER_FALLBACK;
    }
    // Leading zeros are allowed; a value past the bound stops the reading early.
    let mut d: u64 = 0;
    for &c in digits {
        d = d * 10 + u64::from(c - b'0');
        if d > RETRY_AFTER_MAX {
            return RETRY_AFTER_FALLBACK;
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name() -> Name {
        Name([0xab; 32])
    }

    fn ack() -> String {
        "ab".repeat(32)
    }

    fn conf(kind: RequestKind, body: &str) -> Option<Confirmed> {
        confirmed(kind, &name(), 200, body.as_bytes(), &Limits::V2)
    }

    #[test]
    fn built_answers_are_confirmed() {
        let code = Code::parse_written("ABCD-EF23").unwrap();
        for (kind, a, want) in [
            (
                RequestKind::Case,
                Answer::case(&name(), CaseAnswer::Counts),
                Confirmed::Case(CaseAnswer::Counts),
            ),
            (
                RequestKind::Forget,
                Answer::forget(&name(), 7),
                Confirmed::Forget { deleted: 7 },
            ),
            (
                RequestKind::Link,
                Answer::link(&name(), &code, "https://h/\"x\"", 600),
                Confirmed::Link {
                    code,
                    url: "https://h/\"x\"".into(),
                    expires_in: 600,
                },
            ),
            (
                RequestKind::LinkStatus,
                Answer::link_status(&name(), LinkState::Gone),
                Confirmed::LinkStatus(LinkState::Gone),
            ),
            (
                RequestKind::Unlink,
                Answer::unlink(&name()),
                Confirmed::Unlink,
            ),
        ] {
            assert_eq!(a.status, 200);
            assert_eq!(a.retry_after, None);
            assert_eq!(
                confirmed(kind, &name(), a.status, &a.body, &Limits::V2),
                Some(want)
            );
            // Not confirmed for another name, or with another status.
            assert_eq!(
                confirmed(kind, &Name([0x12; 32]), 200, &a.body, &Limits::V2),
                None
            );
            assert_eq!(confirmed(kind, &name(), 201, &a.body, &Limits::V2), None);
        }
        let t = Answer::too_many(30);
        assert_eq!((t.status, t.retry_after), (429, Some(30)));
    }

    #[test]
    fn refusal_bodies_are_fixed_words() {
        // Ruling R9: `{"ok":false,"error":"<a fixed word>"}`, nothing of the request in it.
        let reasons = [
            RefusalReason::TooLong,
            RefusalReason::NotJson(crate::JsonError::Syntax(7)),
            RefusalReason::MemberTwice("evil\"name".into()),
            RefusalReason::WrongMembers,
            RefusalReason::MemberNotString("evil".into()),
            RefusalReason::KeyNotHex,
            RefusalReason::SigNotHex,
            RefusalReason::BadSignature,
            RefusalReason::Payload(crate::PayloadError::BadHex(99)),
            RefusalReason::RulesNotAccepted(123_456_789),
        ];
        for reason in reasons {
            let a = Answer::refusal(&Refusal {
                status: 400,
                reason,
            });
            let body = String::from_utf8(a.body).unwrap();
            let word = body
                .strip_prefix("{\"ok\":false,\"error\":\"")
                .and_then(|r| r.strip_suffix("\"}"))
                .unwrap();
            assert!(
                word.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
                "{body}"
            );
            for leak in ["evil", "7", "99", "123456789"] {
                assert!(!body.contains(leak), "{body}");
            }
        }
    }

    #[test]
    fn what_is_not_confirmed() {
        let a = ack();
        let k = RequestKind::Case;
        assert!(conf(
            k,
            &format!("{{\"ok\":true,\"ack\":\"{a}\",\"state\":\"over\"}}")
        )
        .is_some());
        // Other members are ignored, whatever they hold.
        assert!(conf(
            k,
            &format!("{{\"x\":{{\"y\":[1,2,{{}}]}},\"ok\":true,\"ack\":\"{a}\",\"state\":\"over\",\"deleted\":\"z\"}}")
        )
        .is_some());
        // Escaped spellings decode.
        assert!(conf(
            k,
            &format!("{{\"\\u006fk\":true,\"ack\":\"{a}\",\"state\":\"\\u006fver\"}}")
        )
        .is_some());
        // Ruling R7: only the answer object's own member names count; inside an ignored member
        // nothing is looked at, a name twice there included.
        assert!(conf(
            k,
            &format!(
                "{{\"x\":{{\"y\":1,\"y\":2}},\"ok\":true,\"ack\":\"{a}\",\"state\":\"over\"}}"
            )
        )
        .is_some());
        for bad in [
            format!("{{\"ok\":\"true\",\"ack\":\"{a}\",\"state\":\"over\"}}"),
            format!("{{\"ok\":false,\"ack\":\"{a}\",\"state\":\"over\"}}"),
            format!("{{\"ack\":\"{a}\",\"state\":\"over\"}}"),
            format!(
                "{{\"ok\":true,\"ack\":\"{}\",\"state\":\"over\"}}",
                a.to_uppercase()
            ),
            format!("{{\"ok\":true,\"ack\":\" {a}\",\"state\":\"over\"}}"),
            format!("{{\"ok\":true,\"ack\":\"{a}\",\"state\":\"Over\"}}"),
            format!("{{\"ok\":true,\"ack\":\"{a}\",\"state\":\"over \"}}"),
            format!("{{\"ok\":true,\"ack\":\"{a}\"}}"),
            // A member twice, also when equal, also when spelled differently, also an ignored one.
            format!("{{\"ok\":true,\"ok\":true,\"ack\":\"{a}\",\"state\":\"over\"}}"),
            format!("{{\"ok\":true,\"ack\":\"{a}\",\"st\\u0061te\":\"over\",\"state\":\"over\"}}"),
            format!("{{\"x\":1,\"ok\":true,\"ack\":\"{a}\",\"state\":\"over\",\"x\":1}}"),
            // Not JSON: U+0085 or U+00A0 as white space, a byte-order mark.
            format!("{{\u{85}\"ok\":true,\"ack\":\"{a}\",\"state\":\"over\"}}"),
            format!("{{\u{a0}\"ok\":true,\"ack\":\"{a}\",\"state\":\"over\"}}"),
            format!("\u{feff}{{\"ok\":true,\"ack\":\"{a}\",\"state\":\"over\"}}"),
            format!("[{{\"ok\":true,\"ack\":\"{a}\",\"state\":\"over\"}}]"),
            // Ruling R1: a lone surrogate escape, in a value or in a member name.
            format!("{{\"ok\":true,\"ack\":\"{a}\",\"state\":\"over\",\"x\":\"\\ud800\"}}"),
            format!("{{\"ok\":true,\"ack\":\"{a}\",\"state\":\"over\",\"\\udc00\":1}}"),
        ] {
            assert_eq!(conf(k, &bad), None, "{bad}");
        }
        // Per kind.
        let f = |rest: &str| format!("{{\"ok\":true,\"ack\":\"{a}\"{rest}}}");
        assert_eq!(
            conf(RequestKind::Forget, &f(",\"deleted\":0")),
            Some(Confirmed::Forget { deleted: 0 })
        );
        for bad in [
            ",\"deleted\":-1",
            ",\"deleted\":1.0",
            ",\"deleted\":1e1",
            ",\"deleted\":\"1\"",
            ",\"deleted\":-0",
            "",
        ] {
            assert_eq!(conf(RequestKind::Forget, &f(bad)), None, "{bad}");
        }
        let link = |code: &str, url: &str, e: &str| {
            f(&format!(
                ",\"code\":{code},\"url\":{url},\"expires_in\":{e}"
            ))
        };
        assert!(conf(RequestKind::Link, &link("\"ABCD-2345\"", "\"u\"", "1")).is_some());
        assert!(conf(RequestKind::Link, &link("\"ABCD-2345\"", "\"\"", "600")).is_some());
        for (c, u, e) in [
            ("\"ABCD-2345\"", "\"u\"", "0"),
            ("\"ABCD-2345\"", "\"u\"", "601"),
            ("\"abcd-2345\"", "\"u\"", "5"),
            ("\"ABCD2345\"", "\"u\"", "5"),
            ("\"ABCI-2345\"", "\"u\"", "5"),
            ("\"ABC0-2345\"", "\"u\"", "5"),
            ("\"ABCD-2345\"", "7", "5"),
            ("\"ABCD-2345\"", "null", "5"),
        ] {
            assert_eq!(conf(RequestKind::Link, &link(c, u, e)), None, "{c} {u} {e}");
        }
        assert_eq!(
            conf(RequestKind::LinkStatus, &f(",\"state\":\"pending\"")),
            Some(Confirmed::LinkStatus(LinkState::Pending))
        );
        assert_eq!(
            conf(RequestKind::LinkStatus, &f(",\"state\":\"counts\"")),
            None
        );
        assert_eq!(conf(RequestKind::Case, &f(",\"state\":\"pending\"")), None);
        assert_eq!(conf(RequestKind::Unlink, &f("")), Some(Confirmed::Unlink));
    }

    #[test]
    fn classes() {
        let k = RequestKind::Forget;
        let n = name();
        let l = Limits::V2;
        let c = |s: Option<u16>, b: &[u8]| classify(k, &n, s, b, None, &l);
        assert_eq!(c(Some(410), b""), AnswerClass::Gone);
        for s in [400, 401, 403, 413] {
            assert_eq!(c(Some(s), b""), AnswerClass::RefusedForGood(s));
        }
        assert_eq!(c(Some(409), b""), AnswerClass::Conflict);
        assert_eq!(c(Some(404), b""), AnswerClass::NotFound);
        assert_eq!(c(Some(500), b""), AnswerClass::Other);
        assert_eq!(c(None, b""), AnswerClass::Other);
        assert_eq!(c(Some(200), b"{}"), AnswerClass::Other);
        assert_eq!(c(Some(429), b""), AnswerClass::TooMany { delay: 3600 });
        assert_eq!(
            classify(k, &n, Some(429), b"", Some(b"12"), &l),
            AnswerClass::TooMany { delay: 12 }
        );
    }

    #[test]
    fn retry_after() {
        let d = |v: &str| retry_after_delay(Some(v.as_bytes()));
        assert_eq!(retry_after_delay(None), 3600);
        assert_eq!(d("0"), 0);
        assert_eq!(d("86400"), 86400);
        assert_eq!(d("86401"), 3600);
        assert_eq!(d(" 120\t"), 120);
        assert_eq!(d("05"), 5);
        assert_eq!(d("0120"), 120);
        assert_eq!(d("0000000000000000000000086400"), 86400);
        for other in [
            "",
            "  ",
            "1, 2",
            "000000000000000000000086401",
            "-1",
            "+5",
            "1.5",
            "1e3",
            "Wed, 21 Oct 2015 07:28:00 GMT",
            "99999999999999999999999",
            "5 5",
            "\u{a0}5",
        ] {
            assert_eq!(d(other), 3600, "{other:?}");
        }
    }

    #[test]
    fn wire_integers() {
        assert_eq!(wire_int(b"0"), Some(0));
        assert_eq!(wire_int(b"10"), Some(10));
        assert_eq!(wire_int(b"18446744073709551615"), Some(u64::MAX));
        for bad in [
            &b""[..],
            b"00",
            b"01",
            b"-1",
            b"1a",
            b"18446744073709551616",
        ] {
            assert_eq!(wire_int(bad), None);
        }
    }
}
