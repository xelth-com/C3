//! `words` against `base.json` (section 1 "key", "mark", "snapshot"; section 7 "The request"):
//! the key A of the corpus, its mark, its case id and the five messages as POSTed.

mod common;

use c3_votes::{CaseId, Limits, Payload};
use c3_votes_client::words::{verify, Key};
use common::{corpus, s, seed, unhex};

fn base() -> serde_json::Value {
    corpus(c3_votes::vectors::BASE)
}

// Section 1: "Voter id = the first 32 hex digits of SHA-256("c3-arena-voter-v1\n" || public key)",
// "`mac` = the 32 bytes of SHA-256("c3-arena-mac-v1\n" || seed)".
#[test]
fn key_a_public_key_voter_and_mac() {
    let b = base();
    let k = Key::from_seed(seed(s(&b, "seed")));
    assert_eq!(c3_votes::hex::encode(&k.public_key()), s(&b, "public_key"));
    assert_eq!(k.voter().to_hex(), s(&b, "voter"));
    assert_eq!(c3_votes::hex::encode(&k.mac()), s(&b, "mac"));
}

// Section 1 "mark": 32 hex of HMAC(mac, "mark\n" || consult_id); "snapshot": C = 32 hex of
// HMAC(mac, "case\n" || case digest).
#[test]
fn mark_and_case_id() {
    let b = base();
    let k = Key::from_seed(seed(s(&b, "seed")));
    let m = &b["mark"];
    assert_eq!(k.mark(s(m, "consult_id")), s(m, "value"));
    // a consult_id as section 8 takes a string: white space at both ends removed
    assert_eq!(k.mark(&format!(" {}\t", s(m, "consult_id"))), s(m, "value"));
    let c = &b["case"];
    assert_eq!(
        k.case_id(s(c, "digest")),
        CaseId::from_hex(s(c, "id")).unwrap()
    );
}

// Section 7 "The request": the body `{"key":"<K>","payload":"<E>","sig":"<S>"}`, the signature over
// `c3-arena-v2\n` followed by P, the name = hex of SHA-256(P). Ed25519 signing is deterministic, so
// the corpus's signatures are THE signatures of key A.
#[test]
fn the_five_messages_as_posted() {
    let b = base();
    let k = Key::from_seed(seed(s(&b, "seed")));
    let msgs = b["messages"].as_object().unwrap();
    assert_eq!(msgs.len(), 5);
    for (what, m) in msgs {
        let p = s(m, "payload").as_bytes();
        let payload = Payload::decode(p, &Limits::V2).unwrap_or_else(|e| panic!("{what}: {e}"));
        let signed = k.sign(&payload);
        assert_eq!(signed.name.to_hex(), s(m, "name"), "{what}");
        assert_eq!(c3_votes::hex::encode(&signed.sig), s(m, "sig"), "{what}");
        assert_eq!(signed.body, s(m, "request_body").as_bytes(), "{what}");
        assert_eq!(
            signed.body.len() as u64,
            m["request_body_bytes"].as_u64().unwrap(),
            "{what}"
        );
        assert_eq!(
            c3_votes::signed_bytes(p),
            unhex(s(m, "signed_bytes_hex")),
            "{what}"
        );
        assert!(verify(&k.public_key(), p, &signed.sig), "{what}");
        let mut bad = signed.sig;
        bad[0] ^= 1;
        assert!(!verify(&k.public_key(), p, &bad), "{what}");
    }
}

// K21: "the seed is never printed, logged or in a `Debug`".
#[test]
fn k21_debug_of_a_key_shows_no_seed() {
    let b = base();
    let k = Key::from_seed(seed(s(&b, "seed")));
    let shown = format!("{k:?}{k:#?}");
    assert!(shown.contains(s(&b, "voter")));
    assert!(!shown.contains(s(&b, "seed")));
    assert!(!shown.contains(s(&b, "mac")));
    assert!(!shown.contains("000102030405"));
}
