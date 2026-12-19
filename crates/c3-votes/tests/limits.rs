//! Each production limit and one past it, through the public entry points: the snapshot's
//! choice of form (section 7, form 2), the decoder, and the hub's checks with real signatures.
//! 1024/1025 tokens, 200/201 units, 32/33 players, 32768/32769 bytes.

mod common;

use std::collections::BTreeSet;

use c3_votes::{
    body_len, check_request, merge, CaseContent, CaseId, CaseMessage, CaseState, Checked, Limits,
    Outcome, Payload, PayloadError, Player, Refusal, RefusalReason, Token,
};
use common::{signed_body, test_seed, verify};

const CASE: CaseId = CaseId([0x5a; 16]);

/// Wide enough to build every message these tests need, also those past the limits.
const WIDE: Limits = Limits {
    max_tokens: 1 << 20,
    max_units: 1 << 20,
    max_players: 1 << 20,
    max_body: 1 << 30,
    code_lifetime: 600,
};

fn tokens(n: usize) -> BTreeSet<Token> {
    (0..n as u64)
        .map(|i| Token((i * 7919).to_be_bytes()))
        .collect()
}

/// Players `p00`.. (each name lengthened by `extra[i]` letters), the first `full` of them name
/// every unit as proven, the rest nothing.
fn outcome(units: u32, n: usize, full: usize, extra: &[usize]) -> Outcome {
    let players = (0..n)
        .map(|i| {
            let m = format!("p{i:02}{}", "x".repeat(extra.get(i).copied().unwrap_or(0)));
            let proven = if i < full {
                (1..=units).collect()
            } else {
                vec![]
            };
            Player::new(&m, proven, vec![], vec![]).unwrap()
        })
        .collect();
    Outcome::new(units, players).unwrap()
}

fn wide(seen: BTreeSet<Token>, o: Outcome) -> CaseMessage {
    CaseMessage::seen(CASE, 1, seen, o, &WIDE).unwrap()
}

fn p_of(m: &CaseMessage) -> Vec<u8> {
    Payload::Case(m.clone()).encode()
}

/// The hub's verdict on the signed body of `m`.
fn hub(m: &CaseMessage) -> Result<(), Refusal> {
    let body = signed_body(&test_seed(), &Payload::Case(m.clone()));
    match check_request(&body, &Limits::V2, verify, |_| true) {
        Checked::Refused(r) => Err(r),
        Checked::Verified(v) => v.payload.map(|_| ()),
    }
}

fn is_over(m: &CaseMessage) -> bool {
    matches!(m.content(), CaseContent::Over)
}

fn snapshot(seen: BTreeSet<Token>, o: Outcome) -> CaseMessage {
    CaseMessage::snapshot(CASE, 1, seen, o, &Limits::V2).unwrap()
}

#[test]
fn tokens_1024_and_1025() {
    assert!(!is_over(&snapshot(tokens(1024), Outcome::EMPTY)));
    assert!(is_over(&snapshot(tokens(1025), Outcome::EMPTY)));
    assert_eq!(
        CaseMessage::seen(CASE, 1, tokens(1025), Outcome::EMPTY, &Limits::V2),
        Err(PayloadError::TooManyTokens)
    );
    let at = wide(tokens(1024), Outcome::EMPTY);
    let past = wide(tokens(1025), Outcome::EMPTY);
    assert!(Payload::decode(&p_of(&at), &Limits::V2).is_ok());
    assert_eq!(
        Payload::decode(&p_of(&past), &Limits::V2),
        Err(PayloadError::TooManyTokens)
    );
    assert_eq!(hub(&at), Ok(()));
    assert_eq!(
        hub(&past),
        Err(Refusal {
            status: 400,
            reason: RefusalReason::Payload(PayloadError::TooManyTokens)
        })
    );
    // The merge: a union of 1024 stays, 1025 is over (also when each message is small).
    let a = merge(None, 1, at.content(), &Limits::V2);
    assert!(matches!(a, CaseState::Open { .. }));
    let one_more = CaseContent::Seen {
        seen: [Token([0xff; 8])].into_iter().collect(),
        outcome: Outcome::EMPTY,
    };
    assert_eq!(merge(Some(&a), 1, &one_more, &Limits::V2), CaseState::Over);
}

#[test]
fn units_200_and_201() {
    let o = |u| outcome(u, 2, 1, &[]);
    assert!(!is_over(&snapshot(tokens(1), o(200))));
    assert!(is_over(&snapshot(tokens(1), o(201))));
    assert_eq!(
        CaseMessage::seen(CASE, 1, tokens(1), o(201), &Limits::V2),
        Err(PayloadError::TooManyUnits)
    );
    let at = wide(tokens(1), o(200));
    let past = wide(tokens(1), o(201));
    assert!(Payload::decode(&p_of(&at), &Limits::V2).is_ok());
    assert_eq!(
        Payload::decode(&p_of(&past), &Limits::V2),
        Err(PayloadError::TooManyUnits)
    );
    assert_eq!(hub(&at), Ok(()));
    assert_eq!(
        hub(&past).map_err(|r| r.reason),
        Err(RefusalReason::Payload(PayloadError::TooManyUnits))
    );
}

#[test]
fn players_32_and_33() {
    let o = |n| outcome(1, n, 1, &[]);
    assert!(!is_over(&snapshot(tokens(1), o(32))));
    assert!(is_over(&snapshot(tokens(1), o(33))));
    assert_eq!(
        CaseMessage::seen(CASE, 1, tokens(1), o(33), &Limits::V2),
        Err(PayloadError::TooManyPlayers)
    );
    let at = wide(tokens(1), o(32));
    let past = wide(tokens(1), o(33));
    assert!(Payload::decode(&p_of(&at), &Limits::V2).is_ok());
    assert_eq!(
        Payload::decode(&p_of(&past), &Limits::V2),
        Err(PayloadError::TooManyPlayers)
    );
    assert_eq!(hub(&at), Ok(()));
    assert_eq!(
        hub(&past).map_err(|r| r.reason),
        Err(RefusalReason::Payload(PayloadError::TooManyPlayers))
    );
}

/// A form-1 message (within the token, unit and player limits) whose body is exactly `target`
/// bytes long.
fn form1_with_body(target: usize) -> (BTreeSet<Token>, Outcome) {
    let len = |full: usize, extra: &[usize]| {
        body_len(&p_of(&wide(tokens(1024), outcome(200, 32, full, extra))))
    };
    let mut full = 1;
    while full < 32 && len(full + 1, &[]) <= target {
        full += 1;
    }
    let mut rest = target - len(full, &[]);
    let mut extra = vec![0usize; 32];
    for e in extra.iter_mut() {
        let take = rest.min(61);
        *e = take;
        rest -= take;
    }
    assert_eq!(rest, 0, "cannot reach {target}");
    let o = outcome(200, 32, full, &extra);
    assert_eq!(body_len(&p_of(&wide(tokens(1024), o.clone()))), target);
    (tokens(1024), o)
}

#[test]
fn body_32768_and_32769() {
    let (seen, o) = form1_with_body(32768);
    let at = CaseMessage::seen(CASE, 1, seen.clone(), o.clone(), &Limits::V2).unwrap();
    assert!(!is_over(&snapshot(seen, o)));
    let body = signed_body(&test_seed(), &Payload::Case(at.clone()));
    assert_eq!(body.len(), 32768);
    assert_eq!(hub(&at), Ok(()));
    // The same request with one byte of white space more: 413, before any parsing.
    let mut longer = body.clone();
    longer.push(b' ');
    assert_eq!(
        check_request(&longer, &Limits::V2, verify, |_| true),
        Checked::Refused(Refusal {
            status: 413,
            reason: RefusalReason::TooLong
        })
    );

    let (seen, o) = form1_with_body(32769);
    assert_eq!(
        CaseMessage::seen(CASE, 1, seen.clone(), o.clone(), &Limits::V2),
        Err(PayloadError::BodyTooLong)
    );
    assert!(is_over(&snapshot(seen.clone(), o.clone())));
    let past = wide(seen, o);
    assert_eq!(
        Payload::decode(&p_of(&past), &Limits::V2),
        Err(PayloadError::BodyTooLong)
    );
    let body = signed_body(&test_seed(), &Payload::Case(past.clone()));
    assert_eq!(body.len(), 32769);
    assert_eq!(
        hub(&past),
        Err(Refusal {
            status: 413,
            reason: RefusalReason::TooLong
        })
    );
}

#[test]
fn a_snapshot_needs_a_token_and_a_rules_number() {
    assert_eq!(
        CaseMessage::snapshot(CASE, 1, BTreeSet::new(), Outcome::EMPTY, &Limits::V2),
        Err(PayloadError::NoTokens)
    );
    assert_eq!(
        CaseMessage::snapshot(CASE, 0, tokens(1), Outcome::EMPTY, &Limits::V2),
        Err(PayloadError::RulesZero)
    );
    assert_eq!(CaseMessage::over(CASE, 0), Err(PayloadError::RulesZero));
}
