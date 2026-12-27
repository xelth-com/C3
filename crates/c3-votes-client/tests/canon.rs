//! `canon` and the case digest (stage 1's, ruling R34) against `base.json` (section 8): the canonical texts and the tokens of
//! three ledger entries, three findings and their six events.

#![cfg(feature = "records")]

mod common;

use c3_core::arena::{content_digest, ReplyRecord};
use c3_votes::Token;
use c3_votes_client::canon;
use c3_votes_client::words::Key;
use common::{corpus, s, seed, unhex};

fn base() -> serde_json::Value {
    corpus(c3_votes::vectors::BASE)
}

// Section 8: "case digest = hex of SHA-256("c3-arena-case-v1\n" || F(task) F(purpose) ...)".
#[test]
fn the_case_digest() {
    let b = base();
    let c = &b["case"];
    let key = (
        s(c, "purpose").to_string(),
        s(c, "brief_sha256").to_string(),
        s(c, "tree_sha256").to_string(),
        s(c, "base_commit").to_string(),
        s(c, "diff_sha256").to_string(),
    );
    assert_eq!(content_digest(s(&b, "task"), &key), s(c, "digest"));
    // the same members as an entry holds them
    let e = serde_json::json!({"purpose": key.0, "brief_sha256": key.1, "tree_sha256": key.2,
        "base_commit": key.3, "diff": {"sha256": key.4}});
    assert_eq!(ReplyRecord::from_value(&e).case_key(), key);
}

// Section 8 "a reply": F("reply") F(consult_id) F(n) F(reviewer.provider) F(model) F(coordinator.*)
// F(ids) B(marked); `model` the first not empty of engine_run.model_resolved, reviewer.model,
// model; `marked` - the entry's "arena" equals the mark of the key that makes the token.
#[test]
fn the_three_entries() {
    let b = base();
    let k = Key::from_seed(seed(s(&b, "seed")));
    let digest = s(&b["case"], "digest");
    let entries = b["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    for e in entries {
        let what = s(e, "what");
        let entry = &e["entry"];
        let mark = k.mark(&canon::text(entry.get("consult_id")));
        assert_eq!(canon::model(entry), s(e, "model"), "{what}");
        assert_eq!(
            canon::marked(entry, &mark),
            e["marked"].as_bool().unwrap(),
            "{what}"
        );
        let text = canon::reply_text(entry, &mark);
        assert_eq!(text, unhex(s(e, "text_hex")), "{what}");
        assert_eq!(
            k.token(digest, &text),
            Token::from_hex(s(e, "token")).unwrap(),
            "{what}"
        );
    }
}

// Section 8 "a finding": F("finding") F(id) F(severity); "an event": ... F(k), k = the number of
// earlier events of that finding with the same members up to here.
#[test]
fn the_three_findings_and_their_events() {
    let b = base();
    let k = Key::from_seed(seed(s(&b, "seed")));
    let digest = s(&b["case"], "digest");
    let findings = b["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 3);
    let mut events = 0;
    for f in findings {
        let record = &f["record"];
        let id = canon::text(record.get("id"));
        let text = canon::finding_text(record);
        assert_eq!(text, unhex(s(f, "text_hex")), "{id}");
        assert_eq!(
            k.token(digest, &text),
            Token::from_hex(s(f, "token")).unwrap(),
            "{id}"
        );
        let want = f["events"].as_array().unwrap();
        let got = canon::event_texts(record);
        assert_eq!(got.len(), want.len(), "{id}");
        for (i, ((kk, text), w)) in got.iter().zip(want).enumerate() {
            assert_eq!(*kk as u64, w["k"].as_u64().unwrap(), "{id} event {i}");
            assert_eq!(*text, unhex(s(w, "text_hex")), "{id} event {i}");
            assert_eq!(
                k.token(digest, text),
                Token::from_hex(s(w, "token")).unwrap(),
                "{id} event {i}"
            );
        }
        events += got.len();
    }
    assert_eq!(events, 6);
}
