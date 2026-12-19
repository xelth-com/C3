//! The corpus runner: the vectors were written from the text by a script that is not this crate
//! (council decision 5); the crate is checked against them here. The corpus is `vectors/` beside
//! this crate (`README.md` there describes each file). Of `ledger.json` only the payload bytes,
//! the name, the signature and the body are used - stage 1, tokens and marks are the client's.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use c3_votes::{
    check_payload, check_request, classify, encode_body, h6_confirm, hub_step, merge, message_name,
    remove_run_out, signed_bytes, voter_id, Account, AccountHash, AnswerClass, CaseContent, CaseId,
    CaseMessage, CaseState, Checked, Code, Confirmed, H6Answer, HubContext, HubResult, Limits,
    Merged, Month, Name, Nonce, Outcome, Payload, RequestKind, StoredCase, Token, Verified, Voter,
    VoterId, VoterRead,
};
use serde_json::Value;
use sha2::{Digest, Sha256};

fn read(file: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("vectors")
        .join(file);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn vectors(v: &Value) -> &Vec<Value> {
    v.get("vectors").and_then(Value::as_array).expect("vectors")
}

fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("missing string {key} in {v}"))
}

fn u(v: &Value, key: &str) -> u64 {
    v.get(key)
        .and_then(Value::as_u64)
        .unwrap_or_else(|| panic!("missing integer {key} in {v}"))
}

fn name_of(v: &Value) -> &str {
    s(v, "name")
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2), "odd hex");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn arr<const N: usize>(text: &str) -> [u8; N] {
    unhex(text).try_into().unwrap()
}

/// `body` (ASCII text) or `body_hex`; `None` for `body: null`.
fn body_bytes(v: &Value) -> Option<Vec<u8>> {
    if let Some(h) = v.get("body_hex").and_then(Value::as_str) {
        return Some(unhex(h));
    }
    match v.get("body") {
        Some(Value::String(b)) => Some(b.as_bytes().to_vec()),
        Some(Value::Null) | None => None,
        Some(other) => panic!("body {other}"),
    }
}

fn kind_of(word: &str) -> RequestKind {
    match word {
        "case" => RequestKind::Case,
        "forget" => RequestKind::Forget,
        "link" => RequestKind::Link,
        "link_status" => RequestKind::LinkStatus,
        "unlink" => RequestKind::Unlink,
        other => panic!("kind {other}"),
    }
}

/// Wide enough to rebuild any message of the corpus, also those past the limits.
const WIDE: Limits = Limits {
    max_tokens: 1 << 20,
    max_units: 1 << 20,
    max_players: 1 << 20,
    max_body: 1 << 30,
    code_lifetime: 600,
};

// ---------------------------------------------------------------- base.json

#[test]
fn base() {
    let v = read("base.json");
    let seed: [u8; 32] = arr(s(&v, "seed"));
    assert_eq!(seed, common::test_seed());
    let pk: [u8; 32] = arr(s(&v, "public_key"));
    assert_eq!(common::public_key(&seed), pk);
    assert_eq!(voter_id(&pk).to_hex(), s(&v, "voter"));

    let case_id = s(v.get("case").expect("case"), "id").to_owned();
    let mut tokens: Vec<String> = Vec::new();
    for e in v.get("entries").and_then(Value::as_array).expect("entries") {
        tokens.push(s(e, "token").to_owned());
    }
    for f in v
        .get("findings")
        .and_then(Value::as_array)
        .expect("findings")
    {
        tokens.push(s(f, "token").to_owned());
        for e in f.get("events").and_then(Value::as_array).expect("events") {
            tokens.push(s(e, "token").to_owned());
        }
    }
    tokens.sort();
    tokens.dedup();

    let messages = v
        .get("messages")
        .and_then(Value::as_object)
        .expect("messages");
    assert!(messages.len() >= 5, "section 8 names five messages");
    for (what, m) in messages {
        let p = s(m, "payload").as_bytes().to_vec();
        let payload = Payload::decode(&p, &Limits::V2).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(payload.encode(), p, "{what}");
        let name = message_name(&p);
        assert_eq!(name.to_hex(), s(m, "name"), "{what}");
        assert_eq!(signed_bytes(&p), unhex(s(m, "signed_bytes_hex")), "{what}");
        let sig: [u8; 64] = arr(s(m, "sig"));
        assert!(common::verify(&pk, &signed_bytes(&p), &sig), "{what}");
        let body = encode_body(&pk, &payload, &sig);
        assert_eq!(body, common::signed_body(&seed, &payload), "{what}");
        assert_eq!(body, s(m, "request_body").as_bytes(), "{what}");
        assert_eq!(body.len() as u64, u(m, "request_body_bytes"), "{what}");
        match check_request(&body, &Limits::V2, common::verify, |n| n == 1) {
            Checked::Verified(ver) => {
                assert_eq!(ver.payload.as_ref(), Ok(&payload), "{what}");
                assert_eq!(ver.name, name, "{what}");
                assert_eq!(ver.voter.to_hex(), s(&v, "voter"), "{what}");
            }
            Checked::Refused(r) => panic!("{what}: {r:?}"),
        }
        if let Payload::Case(cm) = &payload {
            assert_eq!(cm.case().to_hex(), case_id, "{what}");
            if let CaseContent::Seen { seen, .. } = cm.content() {
                let got: Vec<String> = seen.iter().map(|t| t.to_hex()).collect();
                assert_eq!(got, tokens, "{what}");
            }
        }
        if let Some(a) = m.get("answer_confirmed").and_then(Value::as_str) {
            assert!(
                c3_votes::confirmed(payload.kind(), &name, 200, a.as_bytes(), &Limits::V2)
                    .is_some(),
                "{what}: {a}"
            );
        }
        for a in m
            .get("answers_not_confirmed")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let a = a.as_str().expect("answer text");
            assert_eq!(
                c3_votes::confirmed(payload.kind(), &name, 200, a.as_bytes(), &Limits::V2),
                None,
                "{what}: {a}"
            );
        }
    }
}

// ---------------------------------------------------------------- requests.json

/// `P` of a body, read with an independent JSON reader (for bodies the hub refuses as too long).
fn payload_of(body: &[u8]) -> Vec<u8> {
    let v: Value = serde_json::from_slice(body).expect("a JSON body");
    s(&v, "payload").as_bytes().to_vec()
}

#[test]
fn requests() {
    let file = read("requests.json");
    let accepted: Vec<u64> = file
        .get("accepted_rules")
        .and_then(Value::as_array)
        .expect("accepted_rules")
        .iter()
        .filter_map(Value::as_u64)
        .collect();
    let rules = |n: u64| accepted.contains(&n);
    let mut count = 0;
    for v in vectors(&file) {
        let name = name_of(v);
        let body = body_bytes(v).expect("body");
        let e = v.get("expect").expect("expect");
        let got = check_request(&body, &Limits::V2, common::verify, rules);
        match s(e, "result") {
            "accepted" => {
                let Checked::Verified(ver) = &got else {
                    panic!("{name}: {got:?}")
                };
                let payload = ver
                    .payload
                    .as_ref()
                    .unwrap_or_else(|r| panic!("{name}: {r:?}"));
                assert_eq!(ver.voter.to_hex(), s(e, "voter"), "{name}");
                assert_eq!(ver.name.to_hex(), s(e, "name"), "{name}");
                assert_eq!(payload.kind(), kind_of(s(e, "kind")), "{name}");
                match payload {
                    Payload::Case(m) => {
                        assert_eq!(m.case().to_hex(), s(e, "case"), "{name}");
                        assert_eq!(m.rules(), u(e, "rules"), "{name}");
                        match (s(e, "form"), m.content()) {
                            ("over", CaseContent::Over) => {}
                            ("case", CaseContent::Seen { seen, outcome }) => {
                                assert_eq!(seen.len() as u64, u(e, "tokens"), "{name}");
                                assert_eq!(u64::from(outcome.units()), u(e, "units"), "{name}");
                                assert_eq!(
                                    outcome.players().len() as u64,
                                    u(e, "players"),
                                    "{name}"
                                );
                            }
                            (form, content) => panic!("{name}: {form} {content:?}"),
                        }
                    }
                    Payload::Link(n) | Payload::LinkStatus(n) => {
                        assert_eq!(n.to_hex(), s(e, "nonce"), "{name}")
                    }
                    Payload::Forget | Payload::Unlink => {}
                }
            }
            "refused" => {
                let status = u(e, "status");
                let (got_status, got_check) = match &got {
                    Checked::Refused(r) => (
                        r.status,
                        match r.status {
                            413 => "size",
                            400 => "envelope",
                            401 => "signature",
                            other => panic!("{name}: status {other}"),
                        },
                    ),
                    Checked::Verified(ver) => match &ver.payload {
                        Err(r) => (r.status, "payload"),
                        Ok(p) => panic!("{name}: accepted {p:?}"),
                    },
                };
                assert_eq!(
                    (u64::from(got_status), got_check),
                    (status, s(e, "check")),
                    "{name}: {got:?}"
                );
            }
            other => panic!("{name}: result {other}"),
        }
        // What C3's own encoder sends for the same content.
        if let Some(enc) = v.get("encoder").and_then(Value::as_str) {
            let p = payload_of(&body);
            let Payload::Case(m) = Payload::decode(&p, &WIDE).expect("a case payload") else {
                panic!("{name}: not a case")
            };
            let CaseContent::Seen { seen, outcome } = m.content() else {
                panic!("{name}: not form 1")
            };
            let snap = CaseMessage::snapshot(
                m.case(),
                m.rules(),
                seen.clone(),
                outcome.clone(),
                &Limits::V2,
            )
            .unwrap();
            match (enc, snap.content()) {
                ("form 1", CaseContent::Seen { .. }) => assert_eq!(snap, m, "{name}"),
                ("form 2", CaseContent::Over) => {}
                (want, got) => panic!("{name}: encoder {want}, got {got:?}"),
            }
        }
        count += 1;
    }
    assert!(count > 100, "{count}");
}

// ---------------------------------------------------------------- answers.json

#[test]
fn answers() {
    let file = read("answers.json");
    for v in vectors(&file) {
        let name = name_of(v);
        let req = v.get("request").expect("request");
        let kind = kind_of(s(req, "kind"));
        let sent = Name::from_hex(s(req, "name")).expect("a name");
        let status = v
            .get("status")
            .and_then(Value::as_u64)
            .map(|n| u16::try_from(n).unwrap());
        let body = body_bytes(v).unwrap_or_default();
        let retry = v
            .get("headers")
            .and_then(|h| h.get("Retry-After"))
            .and_then(Value::as_str)
            .map(|r| r.as_bytes().to_vec());
        let got = classify(kind, &sent, status, &body, retry.as_deref(), &Limits::V2);
        let e = v.get("expect").expect("expect");
        let row = match &got {
            AnswerClass::Confirmed(_) => "confirmed",
            AnswerClass::Gone => "410",
            AnswerClass::RefusedForGood(_) => "refused-for-good",
            AnswerClass::Conflict => "409",
            AnswerClass::NotFound => "404",
            AnswerClass::TooMany { .. } => "429",
            AnswerClass::Other => "anything-else",
        };
        assert_eq!(row, s(e, "row"), "{name}: {got:?}");
        let confirmed = matches!(got, AnswerClass::Confirmed(_));
        assert_eq!(
            Some(confirmed),
            e.get("confirmed").and_then(Value::as_bool),
            "{name}"
        );
        if let AnswerClass::TooMany { delay } = got {
            assert_eq!(delay, u(e, "delay"), "{name}");
        }
        if let AnswerClass::Confirmed(c) = &got {
            let values = e.get("values").expect("values");
            match c {
                Confirmed::Case(st) => assert_eq!(st.as_str(), s(values, "state"), "{name}"),
                Confirmed::LinkStatus(st) => {
                    assert_eq!(st.as_str(), s(values, "state"), "{name}")
                }
                Confirmed::Forget { deleted } => {
                    assert_eq!(*deleted, u(values, "deleted"), "{name}")
                }
                Confirmed::Link {
                    code,
                    url,
                    expires_in,
                } => {
                    assert_eq!(code.written(), s(values, "code"), "{name}");
                    assert_eq!(url, s(values, "url"), "{name}");
                    assert_eq!(*expires_in, u(values, "expires_in"), "{name}");
                }
                Confirmed::Unlink => {
                    assert_eq!(values.as_object().map(|o| o.len()), Some(0), "{name}")
                }
            }
        }
    }
}

// ---------------------------------------------------------------- merge.json

/// An outcome `{"units", "players": "<PL>"}`, built through the crate's own decoder.
fn outcome(v: &Value) -> Outcome {
    let p = format!(
        "{{\"v\":2,\"kind\":\"case\",\"case\":\"{}\",\"rules\":1,\"seen\":[\"0000000000000000\"],\"units\":{},\"players\":[{}]}}",
        "0".repeat(32),
        u(v, "units"),
        s(v, "players")
    );
    match Payload::decode(p.as_bytes(), &WIDE) {
        Ok(Payload::Case(m)) => match m.content() {
            CaseContent::Seen { outcome, .. } => outcome.clone(),
            CaseContent::Over => panic!("over"),
        },
        other => panic!("outcome {v}: {other:?}"),
    }
}

fn token_set(v: &Value) -> BTreeSet<Token> {
    v.as_array()
        .expect("tokens")
        .iter()
        .map(|t| Token::from_hex(t.as_str().expect("token")).expect("token hex"))
        .collect()
}

/// A stored case of `merge.json` (`month` ignored): `null`, `{"over": true}`, or `{U, V, C}`.
fn case_state(v: &Value) -> Option<CaseState> {
    if v.is_null() {
        return None;
    }
    if v.get("over").and_then(Value::as_bool) == Some(true) {
        return Some(CaseState::Over);
    }
    let c = v.get("C").expect("C");
    let merged = match c {
        Value::String(w) if w == "nothing" => Merged::Nothing,
        Value::String(w) if w == "disputed" => Merged::Disputed,
        Value::Object(o) => Merged::One(outcome(o.get("one").expect("one"))),
        other => panic!("C {other}"),
    };
    Some(CaseState::Open {
        seen: token_set(v.get("U").expect("U")),
        rules: u(v, "V"),
        merged,
    })
}

/// A message `{"S", "N", "o"}` or `{"over": true, "N"}`.
fn message(v: &Value) -> (u64, CaseContent) {
    let n = u(v, "N");
    if v.get("over").and_then(Value::as_bool) == Some(true) {
        return (n, CaseContent::Over);
    }
    (
        n,
        CaseContent::Seen {
            seen: token_set(v.get("S").expect("S")),
            outcome: outcome(v.get("o").expect("o")),
        },
    )
}

fn check_result(name: &str, got: &CaseState, v: &Value) {
    assert_eq!(
        Some(got),
        case_state(v.get("after").expect("after")).as_ref(),
        "{name}"
    );
    assert_eq!(got.answer().as_str(), s(v, "state"), "{name}");
    assert_eq!(
        Some(got.counts()),
        v.get("counts").and_then(Value::as_bool),
        "{name}"
    );
}

fn permutations(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![vec![]];
    }
    let mut out = Vec::new();
    for p in permutations(n - 1) {
        for i in 0..=p.len() {
            let mut q = p.clone();
            q.insert(i, n - 1);
            out.push(q);
        }
    }
    out
}

#[test]
fn merges() {
    let file = read("merge.json");
    for v in vectors(&file) {
        let name = name_of(v);
        let limits = Limits {
            max_tokens: usize::try_from(u(v, "limit")).unwrap(),
            ..Limits::V2
        };
        let before = case_state(v.get("before").expect("before"));
        let (n, content) = message(v.get("message").expect("message"));
        let got = merge(before.as_ref(), n, &content, &limits);
        check_result(name, &got, v);
    }
    let sequences = file
        .get("sequences")
        .and_then(Value::as_array)
        .expect("sequences");
    assert!(!sequences.is_empty());
    for v in sequences {
        let name = name_of(v);
        let limits = Limits {
            max_tokens: usize::try_from(u(v, "limit")).unwrap(),
            ..Limits::V2
        };
        let msgs: Vec<(u64, CaseContent)> = v
            .get("messages")
            .and_then(Value::as_array)
            .expect("messages")
            .iter()
            .map(message)
            .collect();
        for order in permutations(msgs.len()) {
            let mut state: Option<CaseState> = None;
            for &i in &order {
                let (n, c) = &msgs[i];
                state = Some(merge(state.as_ref(), *n, c, &limits));
            }
            check_result(&format!("{name} {order:?}"), &state.expect("a state"), v);
        }
    }
}

// ---------------------------------------------------------------- hub.json

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    voter: Voter,
    cases: BTreeMap<CaseId, StoredCase>,
}

type HubState = BTreeMap<VoterId, Entry>;

fn account_hash(account: &str) -> AccountHash {
    AccountHash(Sha256::digest(account.as_bytes()).into())
}

fn month(text: &str) -> Month {
    let (y, m) = text.split_once('-').expect("YYYY-MM");
    Month {
        year: y.parse().unwrap(),
        month: m.parse().unwrap(),
    }
}

fn parse_state(v: &Value) -> HubState {
    let mut out = HubState::new();
    let voters = v.get("voters").and_then(Value::as_object).expect("voters");
    for (id, voter) in voters {
        let id = VoterId::from_hex(id).expect("voter id");
        let entry = match s(voter, "state") {
            "retired" => Entry {
                voter: Voter::Retired,
                cases: BTreeMap::new(),
            },
            "live" => {
                let account = match voter.get("account").expect("account") {
                    Value::String(w) if w == "none" => Account::None,
                    Value::Object(o) => {
                        if let Some(p) = o.get("pending") {
                            Account::Pending {
                                nonce: Nonce::from_hex(s(p, "nonce")).unwrap(),
                                code: Code::parse_written(s(p, "code")).unwrap(),
                                until: u(p, "until"),
                            }
                        } else if let Some(c) = o.get("confirmed") {
                            Account::Confirmed {
                                account: account_hash(s(c, "account")),
                                nonce: Nonce::from_hex(s(c, "nonce")).unwrap(),
                            }
                        } else {
                            panic!("account {o:?}")
                        }
                    }
                    other => panic!("account {other}"),
                };
                let mut cases = BTreeMap::new();
                for (cid, c) in voter
                    .get("cases")
                    .and_then(Value::as_object)
                    .expect("cases")
                {
                    cases.insert(
                        CaseId::from_hex(cid).unwrap(),
                        StoredCase {
                            state: case_state(c).expect("a stored case"),
                            month: month(s(c, "month")),
                        },
                    );
                }
                Entry {
                    voter: Voter::Live { account },
                    cases,
                }
            }
            other => panic!("voter state {other}"),
        };
        out.insert(id, entry);
    }
    out
}

fn holder_of(state: &HubState, code: Code) -> Option<VoterId> {
    state
        .iter()
        .find(|(_, e)| match &e.voter {
            Voter::Live { account } => account.pending_code() == Some(code),
            _ => false,
        })
        .map(|(id, _)| *id)
}

#[test]
fn hub_sequences() {
    let file = read("hub.json");
    for v in vectors(&file) {
        let name = name_of(v);
        let params = v.get("params").expect("params");
        let accepted: Vec<u64> = params
            .get("accepted_rules")
            .and_then(Value::as_array)
            .expect("accepted_rules")
            .iter()
            .filter_map(Value::as_u64)
            .collect();
        let case_cap = u(params, "case_cap");
        let secret = params
            .get("account_secret")
            .and_then(Value::as_bool)
            .expect("account_secret");
        let mut state = parse_state(v.get("initial").expect("initial"));
        let steps = v.get("steps").and_then(Value::as_array).expect("steps");
        for (k, st) in steps.iter().enumerate() {
            let at = u(st, "at");
            let here = format!("{name} step {k}");
            if let Some(req) = st.get("request") {
                let voter = VoterId::from_hex(s(req, "voter")).expect("voter id");
                let p = s(req, "payload").as_bytes().to_vec();
                let verified = Verified {
                    key: [0; 32],
                    sig: [0; 64],
                    voter,
                    name: message_name(&p),
                    payload: check_payload(&p, &Limits::V2, |n| accepted.contains(&n)),
                    p,
                };
                let inject = st.get("inject");
                if let Some(i) = inject.and_then(Value::as_object) {
                    for key in i.keys() {
                        assert!(
                            ["code", "codes", "new_voters_full", "rate_limited"]
                                .contains(&key.as_str()),
                            "{here}: unknown inject {key}"
                        );
                    }
                }
                let flag = |key: &str| {
                    inject
                        .and_then(|i| i.get(key))
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                };
                let full = flag("new_voters_full");
                // Ruling R2: the hub's own per-address rate limit answers before the body is
                // read; no row runs and nothing changes, not even (E3)'s removal.
                if flag("rate_limited") {
                    let answer = c3_votes::Answer::too_many(60);
                    let e = st.get("expect").expect("expect");
                    assert_eq!(u64::from(answer.status), u(e, "status"), "{here}");
                    assert!(answer.retry_after.is_some(), "{here}");
                    let want = parse_state(st.get("after").expect("after"));
                    assert_eq!(state, want, "{here}");
                    continue;
                }
                // The candidate codes in the order the hub draws them (`code` is one of them).
                let codes: Vec<Code> = match inject.and_then(|i| i.get("codes")) {
                    Some(list) => list
                        .as_array()
                        .expect("codes")
                        .iter()
                        .map(|c| Code::parse_written(c.as_str().expect("code")).expect("code"))
                        .collect(),
                    None => inject
                        .and_then(|i| i.get("code"))
                        .and_then(Value::as_str)
                        .map(|c| Code::parse_written(c).expect("code"))
                        .into_iter()
                        .collect(),
                };
                let ctx = HubContext {
                    now: at,
                    limits: Limits::V2,
                    max_cases: case_cap,
                    new_voter_allowed: !full,
                    retry_after: 60,
                    account_secret: secret,
                    url: "https://hub.example/confirm",
                };
                let entry = state.get(&voter).cloned();
                let current = entry.as_ref().map_or(Voter::Unknown, |e| e.voter.clone());
                let case_id = match &verified.payload {
                    Ok(Payload::Case(m)) => Some(m.case()),
                    _ => None,
                };
                let stored = case_id.and_then(|c| entry.as_ref().and_then(|e| e.cases.get(&c)));
                let read = VoterRead {
                    voter: &current,
                    stored_cases: entry.as_ref().map_or(0, |e| e.cases.len() as u64),
                    case: stored,
                };
                // Draw: each `DrawAgain` consumes the next candidate (ruling R6).
                let mut draws = codes.iter();
                let mut candidate = draws.next().map(|&code| c3_votes::CodeCandidate {
                    code,
                    held_by: holder_of(&state, code),
                });
                let step = loop {
                    match hub_step(&verified, &read, &ctx, candidate.as_ref()) {
                        HubResult::Step(step) => break step,
                        HubResult::DrawAgain => {
                            let Some(&code) = draws.next() else {
                                panic!("{here}: no candidate left")
                            };
                            candidate = Some(c3_votes::CodeCandidate {
                                code,
                                held_by: holder_of(&state, code),
                            });
                        }
                    }
                };
                // The answer.
                let e = st.get("expect").expect("expect");
                assert_eq!(
                    u64::from(step.answer.status),
                    u(e, "status"),
                    "{here}: {}",
                    String::from_utf8_lossy(&step.answer.body)
                );
                if step.answer.status == 429 {
                    assert!(step.answer.retry_after.is_some(), "{here}");
                }
                if let Some(want) = e.get("body").and_then(Value::as_object) {
                    let got: Value = serde_json::from_slice(&step.answer.body).expect("JSON");
                    for (key, val) in want {
                        assert_eq!(got.get(key), Some(val), "{here}: {key} in {got}");
                    }
                    // And C3 confirms it - except a link at `until` itself, whose `expires_in`
                    // is 0 (ruling R3: the hub answers it, C3 does not confirm it).
                    let payload = verified.payload.as_ref().expect("a payload");
                    let at_until = got.get("expires_in").and_then(Value::as_u64) == Some(0);
                    assert_eq!(
                        c3_votes::confirmed(
                            payload.kind(),
                            &verified.name,
                            200,
                            &step.answer.body,
                            &Limits::V2
                        )
                        .is_some(),
                        !at_until,
                        "{here}"
                    );
                }
                // The writes.
                let mut entry = entry.unwrap_or(Entry {
                    voter: Voter::Unknown,
                    cases: BTreeMap::new(),
                });
                if let Some(new) = step.voter {
                    entry.voter = new;
                }
                if step.delete_cases || entry.voter == Voter::Retired {
                    entry.cases.clear();
                }
                if let (Some(c), Some(id)) = (step.case, case_id) {
                    entry.cases.insert(id, c);
                }
                if entry.voter == Voter::Unknown {
                    assert!(entry.cases.is_empty(), "{here}");
                } else {
                    state.insert(voter, entry);
                }
            } else if let Some(conf) = st.get("confirm") {
                let typed = s(conf, "typed");
                let hash = account_hash(s(conf, "account"));
                let holder = Code::from_typed(typed).and_then(|c| holder_of(&state, c));
                let record = holder.and_then(|h| state.get(&h)).map(|e| e.voter.clone());
                let r = h6_confirm(typed, hash, record.as_ref(), at);
                let e = st.get("expect").expect("expect");
                match s(e, "confirm") {
                    "confirmed" => {
                        assert_eq!(r.answer, H6Answer::Confirmed, "{here}");
                        assert_eq!(holder.map(|h| h.to_hex()).as_deref(), Some(s(e, "voter")));
                    }
                    "no such code" => assert_eq!(r.answer, H6Answer::NoSuchCode, "{here}"),
                    other => panic!("{here}: {other}"),
                }
                if let (Some(h), Some(new)) = (holder, r.voter) {
                    state.get_mut(&h).expect("holder").voter = new;
                }
            } else if st.get("sweep").and_then(Value::as_bool) == Some(true) {
                for e in state.values_mut() {
                    e.voter = remove_run_out(&e.voter, at).0;
                }
            } else {
                panic!("{here}: unknown step");
            }
            let want = parse_state(st.get("after").expect("after"));
            assert_eq!(state, want, "{here}");
        }
    }
}

// ---------------------------------------------------------------- ledger.json

#[test]
fn ledger_snapshots() {
    let file = read("ledger.json");
    let key = file.get("key").expect("key");
    let seed: [u8; 32] = arr(s(key, "seed"));
    let pk: [u8; 32] = arr(s(key, "public_key"));
    assert_eq!(common::public_key(&seed), pk);
    let rules = u(&file, "rules");
    let mut snapshots = 0;
    for v in vectors(&file) {
        let name = name_of(v);
        let Some(snap) = v
            .get("expect")
            .and_then(|e| e.get("snapshot"))
            .filter(|s| !s.is_null())
        else {
            continue;
        };
        let p = s(snap, "payload").as_bytes().to_vec();
        let payload = Payload::decode(&p, &Limits::V2).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(payload.encode(), p, "{name}");
        assert_eq!(message_name(&p).to_hex(), s(snap, "name"), "{name}");
        let sig: [u8; 64] = arr(s(snap, "sig"));
        assert!(common::verify(&pk, &signed_bytes(&p), &sig), "{name}");
        let body = encode_body(&pk, &payload, &sig);
        assert_eq!(body, s(snap, "body").as_bytes(), "{name}");
        assert_eq!(body, common::signed_body(&seed, &payload), "{name}");
        match check_request(&body, &Limits::V2, common::verify, |n| n == rules) {
            Checked::Verified(ver) => assert_eq!(ver.payload, Ok(payload), "{name}"),
            Checked::Refused(r) => panic!("{name}: {r:?}"),
        }
        snapshots += 1;
    }
    assert!(snapshots > 0);
}

#[test]
fn names_are_unique_across_the_corpus() {
    let mut seen = BTreeSet::new();
    for f in [
        "requests.json",
        "answers.json",
        "merge.json",
        "hub.json",
        "ledger.json",
    ] {
        let file = read(f);
        for v in vectors(&file) {
            assert!(seen.insert(name_of(v).to_owned()), "{f}: {}", name_of(v));
        }
        if let Some(seqs) = file.get("sequences").and_then(Value::as_array) {
            for v in seqs {
                assert!(seen.insert(name_of(v).to_owned()), "{f}: {}", name_of(v));
            }
        }
    }
}
