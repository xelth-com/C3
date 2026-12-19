//! The request of section 7: the body C3 writes, the signed bytes, the message name, the voter
//! id, and the hub's checks in the order the text gives them (413, 400, 401, 400).
//!
//! Signature verification is injected: this crate has no Ed25519 code. The verifier the hub
//! passes must verify strictly and refuse weak keys (section 7: "the signature verifies
//! strictly over `c3-arena-v2\n` followed by `P`, weak keys refused").

use std::fmt;

use sha2::{Digest, Sha256};

use crate::hex;
use crate::json::{self, JsonError, Value};
use crate::limits::Limits;
use crate::payload::{Payload, PayloadError};

/// The prefix of the signed bytes (section 7: "the signature over the bytes `c3-arena-v2\n`
/// followed by `P`").
pub const SIGN_PREFIX: &[u8] = b"c3-arena-v2\n";

/// The prefix of the voter id's hash (section 1: "Voter id = the first 32 hex digits of
/// `SHA-256("c3-arena-voter-v1\n" || the 32 bytes of the public key)`").
pub const VOTER_PREFIX: &[u8] = b"c3-arena-voter-v1\n";

hex_id!(
    /// The name of a message: SHA-256 of `P` (64 hex on the wire, in `ack`).
    Name,
    32
);
hex_id!(
    /// A voter id: the first 16 bytes (32 hex digits) of SHA-256 of the voter prefix and the
    /// public key.
    VoterId,
    16
);

/// The bytes a request's signature is made over: `c3-arena-v2\n` followed by `P`.
pub fn signed_bytes(p: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(SIGN_PREFIX.len() + p.len());
    out.extend_from_slice(SIGN_PREFIX);
    out.extend_from_slice(p);
    out
}

/// The name of a message: SHA-256 of `P` alone, without the prefix.
pub fn message_name(p: &[u8]) -> Name {
    Name(Sha256::digest(p).into())
}

/// The voter id of a public key.
pub fn voter_id(public_key: &[u8; 32]) -> VoterId {
    let mut h = Sha256::new();
    h.update(VOTER_PREFIX);
    h.update(public_key);
    let full: [u8; 32] = h.finalize().into();
    let mut id = [0u8; 16];
    id.copy_from_slice(full.get(..16).unwrap_or(&[0u8; 16]));
    VoterId(id)
}

/// The request body exactly as C3 writes it: `{"key":"<K>","payload":"<E>","sig":"<S>"}`,
/// with `<E>` = `P` with every `"` written as `\"`.
pub fn encode_body(public_key: &[u8; 32], payload: &Payload, signature: &[u8; 64]) -> Vec<u8> {
    let p = payload.encode();
    let mut out = Vec::with_capacity(crate::payload::body_len(&p));
    out.extend_from_slice(b"{\"key\":\"");
    out.extend_from_slice(hex::encode(public_key).as_bytes());
    out.extend_from_slice(b"\",\"payload\":\"");
    for &b in &p {
        if b == b'"' {
            out.push(b'\\');
        }
        out.push(b);
    }
    out.extend_from_slice(b"\",\"sig\":\"");
    out.extend_from_slice(hex::encode(signature).as_bytes());
    out.extend_from_slice(b"\"}");
    out
}

/// Why the hub refused a request before any row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefusalReason {
    /// 413: the body is longer than the limit.
    TooLong,
    /// 400: the body is not a JSON object.
    NotJson(JsonError),
    /// 400: a member name occurs twice after decoding ((E11)).
    MemberTwice(String),
    /// 400: a member other than `key`, `payload`, `sig`, or one of them missing.
    WrongMembers,
    /// 400: `key`, `payload` or `sig` is not a string.
    MemberNotString(String),
    /// 401: `key` is not 64 lowercase hex.
    KeyNotHex,
    /// 401: `sig` is not 128 lowercase hex.
    SigNotHex,
    /// 401: the signature does not verify (strictly; a weak key does not verify).
    BadSignature,
    /// 400: `P` is not one of the six forms with every rule kept.
    Payload(PayloadError),
    /// 400: the rules number is not one the hub accepts.
    RulesNotAccepted(u64),
}

impl fmt::Display for RefusalReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// A refusal of section 7's checks: its status and its named reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// 413, 400 or 401.
    pub status: u16,
    /// Why.
    pub reason: RefusalReason,
}

impl Refusal {
    fn new(status: u16, reason: RefusalReason) -> Refusal {
        Refusal { status, reason }
    }
}

/// A request whose signature verified: the voter is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verified {
    /// The public key `<K>`.
    pub key: [u8; 32],
    /// The signature `<S>`.
    pub sig: [u8; 64],
    /// The voter id of that key.
    pub voter: VoterId,
    /// The name: hex of SHA-256(`P`) - what the hub names in `ack`.
    pub name: Name,
    /// `P` as the hub took it: the decoded value of `payload`.
    pub p: Vec<u8>,
    /// The last check: `P` is one of the six forms with every rule kept and its rules number is
    /// accepted - or the `400` that refuses it. A refusal here still comes after the signature
    /// verified, so (E3)'s clean-up of a run-out attempt applies to it
    /// ([`crate::hub::hub_step`]).
    pub payload: Result<Payload, Refusal>,
}

/// What [`check_request`] answers.
// One value per request, moved once: boxing the large variant buys nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checked {
    /// Refused before the signature verified (413, 400, 401): no voter is known and the hub
    /// touches nothing.
    Refused(Refusal),
    /// The signature verified; the payload check is inside.
    Verified(Verified),
}

impl Checked {
    /// The voter, when the signature verified.
    pub fn voter(&self) -> Option<VoterId> {
        match self {
            Checked::Refused(_) => None,
            Checked::Verified(v) => Some(v.voter),
        }
    }
}

/// The hub's checks of section 7, in its order:
/// 1. the body is at most `limits.max_body` bytes (`413`) - checked before any parsing;
/// 2. it is a JSON object with exactly the three string members `key`, `payload`, `sig` in any
///    JSON spelling, no member name twice after decoding; `P` is the decoded `payload` (`400`);
/// 3. `key` is 64 and `sig` 128 lowercase hex, and `verify(key, c3-arena-v2\n || P, sig)`
///    holds (`401`);
/// 4. `P` is one of the six forms with every rule kept, and its rules number (case messages)
///    is one `rules_accepted` accepts (`400`).
///
/// `verify` must verify strictly and refuse weak keys; `rules_accepted` is the hub's list.
pub fn check_request<V, R>(body: &[u8], limits: &Limits, verify: V, rules_accepted: R) -> Checked
where
    V: Fn(&[u8; 32], &[u8], &[u8; 64]) -> bool,
    R: Fn(u64) -> bool,
{
    // 1. Size, before parsing.
    if body.len() > limits.max_body {
        return Checked::Refused(Refusal::new(413, RefusalReason::TooLong));
    }
    // 2. The envelope.
    let (key, p, sig) = match envelope(body) {
        Ok(parts) => parts,
        Err(reason) => return Checked::Refused(Refusal::new(400, reason)),
    };
    // 3. The key, the signature.
    let Some(key) = hex::decode_lower::<32>(key.as_bytes()) else {
        return Checked::Refused(Refusal::new(401, RefusalReason::KeyNotHex));
    };
    let Some(sig) = hex::decode_lower::<64>(sig.as_bytes()) else {
        return Checked::Refused(Refusal::new(401, RefusalReason::SigNotHex));
    };
    let p = p.into_bytes();
    if !verify(&key, &signed_bytes(&p), &sig) {
        return Checked::Refused(Refusal::new(401, RefusalReason::BadSignature));
    }
    // 4. The payload and the rules number.
    let payload = check_payload(&p, limits, rules_accepted);
    Checked::Verified(Verified {
        key,
        sig,
        voter: voter_id(&key),
        name: message_name(&p),
        p,
        payload,
    })
}

/// Step 4 of [`check_request`] alone: `P` is one of the six forms with every rule kept under
/// `limits`, and its rules number (case messages) is one `rules_accepted` accepts - or the
/// `400` that refuses it. For a hub that has `P` and the voter from elsewhere (a test corpus, a
/// replay); [`check_request`] runs it after the signature.
pub fn check_payload<R>(p: &[u8], limits: &Limits, rules_accepted: R) -> Result<Payload, Refusal>
where
    R: Fn(u64) -> bool,
{
    match Payload::decode(p, limits) {
        Err(e) => Err(Refusal::new(400, RefusalReason::Payload(e))),
        Ok(payload) => match payload.rules() {
            Some(n) if !rules_accepted(n) => {
                Err(Refusal::new(400, RefusalReason::RulesNotAccepted(n)))
            }
            _ => Ok(payload),
        },
    }
}

/// Step 2: exactly the three string members, each once; answers (key, payload, sig) decoded.
fn envelope(body: &[u8]) -> Result<(String, String, String), RefusalReason> {
    let members = json::object_members(body).map_err(RefusalReason::NotJson)?;
    let mut seen: Vec<&str> = Vec::new();
    for (name, _) in &members {
        if seen.contains(&name.as_str()) {
            return Err(RefusalReason::MemberTwice(name.clone()));
        }
        seen.push(name);
    }
    let mut key = None;
    let mut payload = None;
    let mut sig = None;
    for (name, value) in members {
        let slot = match name.as_str() {
            "key" => &mut key,
            "payload" => &mut payload,
            "sig" => &mut sig,
            _ => return Err(RefusalReason::WrongMembers),
        };
        match value {
            Value::Str(s) => *slot = Some(s),
            _ => return Err(RefusalReason::MemberNotString(name)),
        }
    }
    match (key, payload, sig) {
        (Some(k), Some(p), Some(s)) => Ok((k, p, s)),
        _ => Err(RefusalReason::WrongMembers),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yes(_: &[u8; 32], _: &[u8], _: &[u8; 64]) -> bool {
        true
    }

    fn any_rules(_: u64) -> bool {
        true
    }

    fn body(key: &str, payload: &str, sig: &str) -> Vec<u8> {
        format!("{{\"key\":\"{key}\",\"payload\":\"{payload}\",\"sig\":\"{sig}\"}}").into_bytes()
    }

    const FORGET_E: &str = "{\\\"v\\\":2,\\\"kind\\\":\\\"forget\\\"}";

    fn status(c: &Checked) -> u16 {
        match c {
            Checked::Refused(r) => r.status,
            Checked::Verified(v) => match &v.payload {
                Ok(_) => 200,
                Err(r) => r.status,
            },
        }
    }

    #[test]
    fn writes_the_body_template() {
        let b = encode_body(&[0xab; 32], &Payload::Forget, &[0xcd; 64]);
        assert_eq!(b, body(&"ab".repeat(32), FORGET_E, &"cd".repeat(64)));
        assert_eq!(b.len(), crate::payload::body_len(&Payload::Forget.encode()));
    }

    #[test]
    fn name_and_signed_bytes_and_voter() {
        let p = Payload::Forget.encode();
        assert_eq!(signed_bytes(&p), [b"c3-arena-v2\n".as_slice(), &p].concat());
        assert_eq!(
            message_name(b"abc").to_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let mut h = Sha256::new();
        h.update(b"c3-arena-voter-v1\n");
        h.update([9u8; 32]);
        let full = hex::encode(&h.finalize());
        assert_eq!(voter_id(&[9; 32]).to_hex(), full[..32]);
    }

    #[test]
    fn checks_in_order() {
        let k = "ab".repeat(32);
        let s = "cd".repeat(64);
        let ok = body(&k, FORGET_E, &s);
        assert_eq!(
            status(&check_request(&ok, &Limits::V2, yes, any_rules)),
            200
        );
        // Any JSON spelling: white space, member order, escapes.
        let spelled = format!(
            " {{ \"sig\" : \"{s}\" ,\r\n\"p\\u0061yload\":\"{FORGET_E}\",\t\"key\":\"\\u0061{}\" }} ",
            &k[1..]
        );
        let c = check_request(spelled.as_bytes(), &Limits::V2, yes, any_rules);
        assert_eq!(status(&c), 200);
        // 413 comes before everything, even for a body that is not JSON.
        let long = vec![b'x'; 32769];
        assert_eq!(
            check_request(&long, &Limits::V2, yes, any_rules),
            Checked::Refused(Refusal::new(413, RefusalReason::TooLong))
        );
        // 400 before 401: a bad envelope with a bad key.
        let dup = format!(
            "{{\"key\":\"x\",\"payload\":\"{FORGET_E}\",\"sig\":\"{s}\",\"k\\u0065y\":\"x\"}}"
        );
        assert_eq!(
            check_request(dup.as_bytes(), &Limits::V2, yes, any_rules),
            Checked::Refused(Refusal::new(400, RefusalReason::MemberTwice("key".into())))
        );
        // 401 before the payload's 400.
        let upper = body(&"AB".repeat(32), "nonsense", &s);
        assert_eq!(
            check_request(&upper, &Limits::V2, yes, any_rules),
            Checked::Refused(Refusal::new(401, RefusalReason::KeyNotHex))
        );
        let no = |_: &[u8; 32], _: &[u8], _: &[u8; 64]| false;
        assert_eq!(
            check_request(&body(&k, "nonsense", &s), &Limits::V2, no, any_rules),
            Checked::Refused(Refusal::new(401, RefusalReason::BadSignature))
        );
        // The payload's 400 after the signature: the voter is known.
        let c = check_request(&body(&k, "nonsense", &s), &Limits::V2, yes, any_rules);
        assert_eq!(status(&c), 400);
        assert_eq!(c.voter(), Some(voter_id(&[0xab; 32])));
    }

    #[test]
    fn envelope_refusals() {
        let k = "ab".repeat(32);
        let s = "cd".repeat(64);
        for (b, why) in [
            (b"[]".to_vec(), "array"),
            (
                format!("{{\"key\":\"{k}\",\"payload\":\"{FORGET_E}\"}}").into_bytes(),
                "missing",
            ),
            (
                format!("{{\"key\":\"{k}\",\"payload\":\"{FORGET_E}\",\"sig\":\"{s}\",\"x\":1}}")
                    .into_bytes(),
                "extra",
            ),
            (
                format!("{{\"key\":\"{k}\",\"payload\":7,\"sig\":\"{s}\"}}").into_bytes(),
                "number",
            ),
            (
                format!("\u{feff}{{\"key\":\"{k}\",\"payload\":\"{FORGET_E}\",\"sig\":\"{s}\"}}")
                    .into_bytes(),
                "bom",
            ),
            (
                format!("{{\u{85}\"key\":\"{k}\",\"payload\":\"{FORGET_E}\",\"sig\":\"{s}\"}}")
                    .into_bytes(),
                "nel",
            ),
            (
                format!("{{\"key\":\"{k}\",\"key\":\"{k}\",\"payload\":\"{FORGET_E}\",\"sig\":\"{s}\"}}")
                    .into_bytes(),
                "twice",
            ),
            (
                format!("{{\"key\":\"{k}\",\"payload\":\"\\ud800\",\"sig\":\"{s}\"}}").into_bytes(),
                "lone surrogate (R1)",
            ),
        ] {
            assert_eq!(
                status(&check_request(&b, &Limits::V2, yes, any_rules)),
                400,
                "{why}"
            );
        }
    }

    #[test]
    fn rules_not_accepted_is_400_after_the_signature() {
        use crate::payload::{CaseId, CaseMessage};
        let p = Payload::Case(CaseMessage::over(CaseId([1; 16]), 7).unwrap());
        let b = encode_body(&[1; 32], &p, &[2; 64]);
        let c = check_request(&b, &Limits::V2, yes, |n| n != 7);
        match c {
            Checked::Verified(v) => assert_eq!(
                v.payload,
                Err(Refusal::new(400, RefusalReason::RulesNotAccepted(7)))
            ),
            other => panic!("{other:?}"),
        }
        let c = check_request(&b, &Limits::V2, yes, |n| n == 7);
        assert_eq!(status(&c), 200);
    }
}
