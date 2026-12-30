//! `cases` against all 14 vectors of `ledger.json` and the client's own `ledger2.json` (section 1, section 7, section 8; K9-K11): the
//! predicates, the player keys (E8), the order of the replies (E2), the evidence with its texts and
//! tokens, the names (E9, R5, R6), the stage-1 result, the sent outcome (E5, R22) and the snapshot
//! as POSTed.

#![cfg(feature = "records")]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use c3_core::arena::case_vote;
use c3_votes::{CaseId, CaseMessage, Payload, Token};
use c3_votes_client::canon;
use c3_votes_client::cases::{read_task, snapshot, CaseRead, NameSource, RecordsError, Snapshot};
use c3_votes_client::words::Key;
use common::{corpus, s, seed, unhex};
use serde_json::Value;

/// The rules number of the two corpora: their messages carry it, whatever the build's is.
const CORPUS_RULES: u64 = 1;

fn ledger() -> Value {
    corpus(c3_votes::vectors::LEDGER)
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

/// A substituted name function: section 8's model to the token (`ledger2.json`'s `name_table`).
struct Substituted(BTreeMap<String, String>);

impl NameSource for Substituted {
    fn token(&self, _entry: &Value, model: &str) -> Option<String> {
        Some(self.0.get(model).cloned().unwrap_or_else(|| "other".into()))
    }
}

/// The name function of a vector: its `name_table` where it has one, else the build's tables.
fn names_of(v: &Value) -> Box<dyn NameSource> {
    match v.get("name_table").and_then(Value::as_object) {
        Some(t) => Box::new(Substituted(
            t.iter()
                .map(|(m, tok)| (m.clone(), tok.as_str().unwrap().to_string()))
                .collect(),
        )),
        None => Box::new(common::tables::build()),
    }
}

/// The task of a vector, read under key A.
fn read_vector(v: &Value, key: &Key) -> Result<Vec<CaseRead>, RecordsError> {
    read_task(
        s(v, "task"),
        &v["sessions_json"],
        &v["findings_json"],
        key,
        CORPUS_RULES,
        names_of(v).as_ref(),
        &common::identity::ByKey,
    )
}

/// The case `expect` describes, and every case of the task.
fn read(v: &Value, expect: &Value, key: &Key) -> (CaseRead, Vec<CaseRead>) {
    let all = read_vector(v, key).unwrap_or_else(|e| panic!("{}: {e:?}", s(v, "name")));
    let digest = s(expect, "digest");
    let case = all
        .iter()
        .find(|c| c.digest == digest)
        .unwrap_or_else(|| panic!("{}: no group of digest {digest}", s(v, "name")))
        .clone();
    (case, all)
}

/// `<U>` and `<PL>` of an outcome as `merge.json` writes them.
fn outcome_parts(o: &c3_votes::Outcome) -> (u64, String) {
    let w = String::from_utf8(o.wire_bytes()).unwrap();
    let pl = w
        .split_once(",\"players\":[")
        .map(|(_, rest)| rest.strip_suffix(']').unwrap().to_string())
        .unwrap();
    (u64::from(o.units()), pl)
}

#[test]
fn all_fourteen_vectors() {
    let l = ledger();
    let key = Key::from_seed(seed(s(&l["key"], "seed")));
    assert_eq!(l["rules"].as_u64(), Some(CORPUS_RULES));
    let vectors = l["vectors"].as_array().unwrap();
    assert_eq!(vectors.len(), 14);
    let failures = check_all(vectors, &key);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every vector of `ledger2.json` (the client's own: R20-R22, R25, R34, R36, E2, E9).
#[test]
fn ledger2_vectors() {
    let l = corpus(include_str!("../vectors/ledger2.json"));
    let key = Key::from_seed(seed(s(&l["key"], "seed")));
    assert_eq!(l["rules"].as_u64(), Some(CORPUS_RULES));
    let vectors = l["vectors"].as_array().unwrap();
    assert_eq!(vectors.len(), 73);
    let failures = check_all(vectors, &key);
    assert!(
        failures.is_empty(),
        "{} of 73 vectors disagree:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn check_all(vectors: &[Value], key: &Key) -> Vec<String> {
    let mut failures = Vec::new();
    for v in vectors {
        let name = s(v, "name").to_string();
        if let Err(e) = std::panic::catch_unwind(|| check(v, key)) {
            let why = e
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            failures.push(format!("{name}: {why}"));
        }
    }
    failures
}

/// The three forms of `expect` (`vectors/README.md`): the object of the task's one case, every case
/// of a task, or `TaskNotRead` (R36).
fn check(v: &Value, key: &Key) {
    let name = s(v, "name");
    match &v["expect"] {
        Value::String(w) => {
            assert_eq!(w, "TaskNotRead", "{name}");
            assert_eq!(
                read_vector(v, key).unwrap_err(),
                RecordsError::FindingsUnread,
                "{name}"
            );
        }
        e => match e.get("cases").and_then(Value::as_array) {
            Some(cases) => {
                let want: BTreeSet<&str> = cases.iter().map(|c| s(c, "digest")).collect();
                assert_eq!(want.len(), cases.len(), "{name}: one digest a case (R34)");
                let all = read_vector(v, key).unwrap();
                let got: BTreeSet<&str> = all.iter().map(|c| c.digest.as_str()).collect();
                assert_eq!(got, want, "{name}: the task's cases");
                cases.iter().for_each(|c| check_case(v, c, key));
            }
            None => check_case(v, e, key),
        },
    }
}

fn check_case(v: &Value, e: &Value, key: &Key) {
    let name = s(v, "name");
    let (case, _) = read(v, e, key);
    let consults = v["sessions_json"]["codex"]["consults"].as_array().unwrap();
    // section 8's reading of a consult id (R20, R25)
    let consult_id = |i: usize| canon::text(consults[i].get("consult_id"));
    // stage 1's display names (not sent) are compared last, so a difference there hides nothing
    let mut shown: Vec<(String, String)> = Vec::new();

    // section 8: the case digest and C
    assert_eq!(
        case.case,
        CaseId::from_hex(s(e, "case")).unwrap(),
        "{name}: C"
    );
    // (E2) the replies in the order (n, consult_id)
    let replies: Vec<String> = case.replies.iter().map(|r| r.consult_id.clone()).collect();
    assert_eq!(replies, strings(&e["replies"]), "{name}: replies");
    // section 1 "evidence": every link any event ever named
    let mut used: Vec<String> = case.findings.iter().map(|f| f.id.clone()).collect();
    used.sort();
    assert_eq!(used, strings(&e["findings_used"]), "{name}: findings_used");
    // section 1: mine, whole, contested (E8), decided
    for (what, got) in [
        ("mine", case.mine),
        ("whole", case.whole),
        ("contested", case.contested),
        ("decided", case.decided),
    ] {
        assert_eq!(Some(got), e[what].as_bool(), "{name}: {what}");
    }
    assert_eq!(
        case.player_keys,
        strings(&e["player_keys"]),
        "{name}: player_keys"
    );

    // section 8: the evidence, text by text, token by token
    let ev = &e["evidence"];
    let want_replies = ev["replies"].as_array().unwrap();
    assert_eq!(case.replies.len(), want_replies.len(), "{name}");
    for (r, w) in case.replies.iter().zip(want_replies) {
        assert_eq!(r.consult_id, s(w, "consult_id"), "{name}");
        assert_eq!(r.model, s(w, "model"), "{name}: model of {}", r.consult_id);
        assert_eq!(
            Some(r.marked),
            w["marked"].as_bool(),
            "{name}: marked {}",
            r.consult_id
        );
        assert_eq!(
            r.text,
            unhex(s(w, "text_hex")),
            "{name}: text of {}",
            r.consult_id
        );
        assert_eq!(r.token, Token::from_hex(s(w, "token")).unwrap(), "{name}");
    }
    let want_findings = ev["findings"].as_array().unwrap();
    assert_eq!(case.findings.len(), want_findings.len(), "{name}");
    for (f, w) in case.findings.iter().zip(want_findings) {
        assert_eq!(f.id, s(w, "id"), "{name}");
        assert_eq!(f.text, unhex(s(w, "text_hex")), "{name}: text of {}", f.id);
        assert_eq!(f.token, Token::from_hex(s(w, "token")).unwrap(), "{name}");
        let we = w["events"].as_array().unwrap();
        assert_eq!(f.events.len(), we.len(), "{name}: events of {}", f.id);
        for (i, (x, y)) in f.events.iter().zip(we).enumerate() {
            assert_eq!(
                Some(x.k as u64),
                y["k"].as_u64(),
                "{name}: {} event {i}",
                f.id
            );
            assert_eq!(
                x.text,
                unhex(s(y, "text_hex")),
                "{name}: {} event {i}",
                f.id
            );
            assert_eq!(x.token, Token::from_hex(s(y, "token")).unwrap(), "{name}");
        }
    }
    let seen: BTreeSet<Token> = e["seen"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| Token::from_hex(t.as_str().unwrap()).unwrap())
        .collect();
    assert_eq!(case.seen, seen, "{name}: seen");

    let snap = snapshot(&case);
    if e["snapshot"].is_null() {
        assert!(
            !matches!(snap, Snapshot::Message(_)),
            "{name}: no snapshot is made, got {snap:?}"
        );
        assert!(e["outcome"].is_null() && e["names"].is_null(), "{name}");
        // the reason is the first predicate that fails
        let why = if !case.mine {
            Snapshot::NotMine
        } else if !case.contested {
            Snapshot::NotContested
        } else {
            Snapshot::NotDecided
        };
        assert_eq!(snap, why, "{name}");
        return;
    }

    // (E9, R5, R6) the names: the token of the tables for the entry with section 8's model
    let names = e["names"].as_object().unwrap();
    // `names` is keyed by the consult id, which two replies of one case may share (R36): one name a
    // reply, and no id without a reply
    assert_eq!(case.names.len(), case.replies.len(), "{name}: names");
    let ids: BTreeSet<&str> = case.replies.iter().map(|r| r.consult_id.as_str()).collect();
    let named: BTreeSet<&str> = names.keys().map(String::as_str).collect();
    assert_eq!(ids, named, "{name}: names");
    for (r, n) in case.replies.iter().zip(&case.names) {
        assert_eq!(
            n.token(),
            names[&r.consult_id].as_str(),
            "{name}: name of {}",
            r.consult_id
        );
    }

    // section 1 "sent outcome" (E5, E9, R22)
    let (units, pl) = outcome_parts(&case.outcome);
    assert_eq!(Some(units), e["outcome"]["units"].as_u64(), "{name}: units");
    assert_eq!(pl, s(&e["outcome"], "players"), "{name}: players");

    // the stage-1 result, where stage 1 lists the case
    let st = &e["stage1"];
    match &case.stage1 {
        None => {
            // stage 1 lists no case of one player (`ledger-e8-left-out` is contested with one)
            assert!(
                st.is_null() || st["players"].as_array().map(Vec::len) == Some(1),
                "{name}: stage 1 lists no case"
            );
            assert!(st["vote"].is_null(), "{name}");
        }
        Some(c) => {
            let players = st["players"].as_array().unwrap();
            assert_eq!(c.players.len(), players.len(), "{name}: stage-1 players");
            for (p, w) in c.players.iter().zip(players) {
                shown.push((p.model.clone(), s(w, "name").to_string()));
                assert_eq!(p.key, s(w, "key"), "{name}");
                assert_eq!(Some(p.n), w["n"].as_i64(), "{name}");
                assert_eq!(
                    consult_id(p.reply),
                    s(w, "consult_id"),
                    "{name}: reply of {}",
                    p.key
                );
                for (got, field) in [
                    (&p.proven, "proven"),
                    (&p.refuted, "refuted"),
                    (&p.named_lower, "named_lower"),
                ] {
                    let got: Vec<String> = got.iter().cloned().collect();
                    assert_eq!(got, strings(&w[field]), "{name}: {field} of {}", p.key);
                }
            }
            assert_eq!(c.left_out, strings(&st["left_out"]), "{name}: left_out");
            match (case_vote(c), st["vote"].is_null()) {
                (None, true) => {}
                (Some(vote), false) => {
                    assert_eq!(
                        Some(u64::from(vote.units)),
                        st["vote"]["units"].as_u64(),
                        "{name}"
                    );
                    assert_eq!(
                        st["units"].as_array().unwrap().len() as u32,
                        vote.units,
                        "{name}"
                    );
                    let wp = st["vote"]["players"].as_array().unwrap();
                    for (p, w) in vote.players.iter().zip(wp) {
                        let nums = |f: &str| -> Vec<u32> {
                            w[f].as_array()
                                .unwrap()
                                .iter()
                                .map(|x| x.as_u64().unwrap() as u32)
                                .collect()
                        };
                        assert_eq!(p.proven, nums("proven"), "{name}");
                        assert_eq!(p.lost, nums("lost"), "{name}");
                        assert_eq!(p.lower, nums("lower"), "{name}");
                    }
                }
                (got, _) => panic!("{name}: vote {got:?} against {}", st["vote"]),
            }
        }
    }

    // section 7: the message, as C3 writes and signs it
    let Snapshot::Message(m) = snap else {
        panic!("{name}: a snapshot is made, got {snap:?}");
    };
    let want = &e["snapshot"];
    let payload = Payload::Case(m.clone());
    assert_eq!(
        payload.encode(),
        s(want, "payload").as_bytes(),
        "{name}: payload"
    );
    let signed = key.sign(&payload);
    assert_eq!(signed.name.to_hex(), s(want, "name"), "{name}: name");
    assert_eq!(
        c3_votes::hex::encode(&signed.sig),
        s(want, "sig"),
        "{name}: sig"
    );
    assert_eq!(signed.body, s(want, "body").as_bytes(), "{name}: body");
    // the snapshot is a pure function of (records, key, rules number)
    let (again, _) = read(v, e, key);
    assert_eq!(snapshot(&again), Snapshot::Message(m.clone()), "{name}");
    let _: &CaseMessage = &m;
    for (got, want) in shown {
        assert_eq!(got, want, "{name}: stage 1's display name");
    }
}

// (E2) `ledger-e2-tied-n`: two replies with one n stand in the order of their consult_id - the
// reply `39393939-...` counts for its model, so F03-2 is a unit. With stage 1 before this build
// (order by n alone, the file's order) the reply `3c3c3c3c-...` counted.
#[test]
fn e2_the_tied_n_counts_the_smaller_consult_id() {
    let l = ledger();
    let key = Key::from_seed(seed(s(&l["key"], "seed")));
    let v = l["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| s(v, "name") == "ledger-e2-tied-n")
        .unwrap();
    let (case, _) = read(v, &v["expect"], &key);
    let c = case.stage1.as_ref().unwrap();
    let mistral = c
        .players
        .iter()
        .find(|p| p.key == "mistral-large-4")
        .unwrap();
    let consults = v["sessions_json"]["codex"]["consults"].as_array().unwrap();
    assert!(s(&consults[mistral.reply], "consult_id").starts_with("39393939"));
    assert_eq!(case.outcome.units(), 4);
}

// The other groups of a task are read too: every group of eligible replies is a case read.
#[test]
fn every_group_is_read() {
    let l = ledger();
    let key = Key::from_seed(seed(s(&l["key"], "seed")));
    for v in l["vectors"].as_array().unwrap() {
        let (_, all) = read(v, &v["expect"], &key);
        let digests: BTreeSet<&str> = all.iter().map(|c| c.digest.as_str()).collect();
        assert_eq!(digests.len(), all.len(), "{}", s(v, "name"));
    }
}
