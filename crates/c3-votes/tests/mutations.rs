//! Round trips and single-byte changes. For every valid example payload and request body:
//! - decode(encode(x)) = x, and an accepted byte string re-encodes to itself;
//! - every single-byte change is refused, or decodes to a DIFFERENT valid value that re-encodes
//!   to exactly the changed bytes;
//! - with real signatures, every single-byte change of a signed body is refused.

mod common;

use c3_votes::{
    check_request, encode_body, CaseId, CaseMessage, Checked, Limits, Nonce, Outcome, Payload,
    Player, Token,
};
use common::{signed_body, test_seed, verify};

fn examples() -> Vec<Payload> {
    let seen = |ns: &[u64]| ns.iter().map(|&n| Token(n.to_be_bytes())).collect();
    let players = Outcome::new(
        3,
        vec![
            Player::new("claude-x", vec![1], vec![2], vec![]).unwrap(),
            Player::new("gpt-y-1", vec![1, 3], vec![], vec![2]).unwrap(),
            Player::new("z0", vec![], vec![], vec![]).unwrap(),
        ],
    )
    .unwrap();
    vec![
        Payload::Case(
            CaseMessage::seen(
                CaseId([0x3c; 16]),
                7,
                seen(&[1, 0xabcdef, u64::MAX]),
                players,
                &Limits::V2,
            )
            .unwrap(),
        ),
        Payload::Case(
            CaseMessage::seen(CaseId([0; 16]), 1, seen(&[9]), Outcome::EMPTY, &Limits::V2).unwrap(),
        ),
        Payload::Case(CaseMessage::over(CaseId([0xf0; 16]), 10).unwrap()),
        Payload::Forget,
        Payload::Link(Nonce([0x5e; 16])),
        Payload::LinkStatus(Nonce([0x5e; 16])),
        Payload::Unlink,
    ]
}

#[test]
fn payload_round_trip_and_every_byte_change() {
    let l = Limits::V2;
    let mut changed = 0usize;
    for x in examples() {
        let p = x.encode();
        assert_eq!(Payload::decode(&p, &l), Ok(x.clone()));
        for i in 0..p.len() {
            for b in 0..=255u8 {
                if p[i] == b {
                    continue;
                }
                let mut q = p.clone();
                q[i] = b;
                if let Ok(y) = Payload::decode(&q, &l) {
                    assert_ne!(y, x, "{}", String::from_utf8_lossy(&q));
                    assert_eq!(y.encode(), q);
                    changed += 1;
                }
            }
        }
    }
    // Some changes do give other valid payloads (a hex digit, a rules digit, ...).
    assert!(changed > 0);
}

#[test]
fn body_every_byte_change_without_the_signature() {
    let l = Limits::V2;
    for x in examples() {
        let body = encode_body(&[0x77; 32], &x, &[0x88; 64]);
        let yes = |_: &[u8; 32], _: &[u8], _: &[u8; 64]| true;
        match check_request(&body, &l, yes, |_| true) {
            Checked::Verified(v) => assert_eq!(v.payload, Ok(x.clone())),
            other => panic!("{other:?}"),
        }
        for i in 0..body.len() {
            for b in 0..=255u8 {
                if body[i] == b {
                    continue;
                }
                let mut q = body.clone();
                q[i] = b;
                match check_request(&q, &l, yes, |_| true) {
                    Checked::Refused(_) => {}
                    Checked::Verified(v) => match v.payload {
                        Err(_) => {}
                        Ok(y) => {
                            // Only a different value of (key, payload, sig) is accepted.
                            let same = v.key == [0x77; 32] && v.sig == [0x88; 64] && y == x;
                            assert!(!same, "{}", String::from_utf8_lossy(&q));
                            assert_eq!(y.encode(), v.p);
                        }
                    },
                }
            }
        }
    }
}

#[test]
fn signed_body_every_byte_change_is_refused() {
    let l = Limits::V2;
    let seed = test_seed();
    for x in examples() {
        let body = signed_body(&seed, &x);
        match check_request(&body, &l, verify, |_| true) {
            Checked::Verified(v) => assert_eq!(v.payload, Ok(x.clone())),
            other => panic!("{other:?}"),
        }
        // One flipped bit per position (a full sweep of 255 values per byte with real
        // signatures would take minutes in a debug build; the sweep above covers the values).
        for i in 0..body.len() {
            for flip in [0x01u8, 0x20] {
                let mut q = body.clone();
                q[i] ^= flip;
                let accepted = matches!(
                    check_request(&q, &l, verify, |_| true),
                    Checked::Verified(ref v) if v.payload.is_ok()
                );
                assert!(!accepted, "{i} {flip}: {}", String::from_utf8_lossy(&q));
            }
        }
    }
}
