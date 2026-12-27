//! Every cell of the hub's table (section 6, H1-H6), (E3), (E4), the caps, and code issuance,
//! through the public entry points. Each `200` a row gives is also read back by the client's
//! `confirmed`, so the two sides of the crate agree.

use std::collections::BTreeSet;

use c3_votes::{
    check_request, confirmed, encode_body, h6_confirm, hub_step, Account, AccountHash, Answer,
    CaseAnswer, CaseId, CaseMessage, CaseState, Checked, Code, CodeCandidate, Confirmed, H6Answer,
    HubContext, HubResult, Limits, LinkState, Merged, Month, Nonce, Outcome, Payload, Player, Step,
    StoredCase, Token, Verified, Voter, VoterRead,
};

const NOW: u64 = 1_797_638_400; // 2026-12-19T00:00:00Z
const KEY: [u8; 32] = [0x42; 32];
const X: Nonce = Nonce([0x0a; 16]);
const Y: Nonce = Nonce([0x0b; 16]);

fn verified(p: &Payload) -> Verified {
    let body = encode_body(&KEY, p, &[0; 64]);
    match check_request(&body, &Limits::V2, |_, _, _| true, |n| n <= 5) {
        Checked::Verified(v) => v,
        Checked::Refused(r) => panic!("{r:?}"),
    }
}

fn ctx() -> HubContext<'static> {
    HubContext {
        now: NOW,
        limits: Limits::V2,
        max_cases: 3,
        new_voter_allowed: true,
        retry_after: 60,
        account_secret: true,
        url: "https://hub.example/confirm",
    }
}

fn read(voter: &Voter) -> VoterRead<'_> {
    VoterRead {
        voter,
        stored_cases: 0,
        case: None,
    }
}

fn step(r: HubResult) -> Step {
    match r {
        HubResult::Step(s) => s,
        HubResult::DrawAgain => panic!("needs a code"),
    }
}

fn run(p: &Payload, voter: &Voter, c: &HubContext<'_>, cand: Option<&CodeCandidate>) -> Step {
    step(hub_step(&verified(p), &read(voter), c, cand))
}

/// The client's reading of a `200` the hub built.
fn client(p: &Payload, a: &Answer) -> Option<Confirmed> {
    confirmed(
        p.kind(),
        &c3_votes::message_name(&p.encode()),
        a.status,
        &a.body,
        &Limits::V2,
    )
}

fn tok(n: u64) -> Token {
    Token(n.to_be_bytes())
}

fn players() -> Outcome {
    Outcome::new(
        1,
        vec![
            Player::new("aa", vec![1], vec![], vec![]).unwrap(),
            Player::new("bb", vec![], vec![], vec![]).unwrap(),
        ],
    )
    .unwrap()
}

fn case_msg(case: u8, seen: &[u64], rules: u64, o: Outcome) -> Payload {
    Payload::Case(
        CaseMessage::seen(
            CaseId([case; 16]),
            rules,
            seen.iter().map(|&n| tok(n)).collect(),
            o,
            &Limits::V2,
        )
        .unwrap(),
    )
}

fn live(account: Account) -> Voter {
    Voter::Live { account }
}

fn pending(nonce: Nonce, bits: u64, until: u64) -> Account {
    Account::Pending {
        nonce,
        code: Code::from_bits(bits),
        until,
    }
}

fn fresh(bits: u64) -> CodeCandidate {
    CodeCandidate {
        code: Code::from_bits(bits),
        held_by: None,
    }
}

fn no_writes(s: &Step) {
    assert_eq!(s.voter, None);
    assert_eq!(s.case, None);
    assert!(!s.delete_cases);
    assert_eq!(s.expired, None);
    assert_eq!(s.released, None);
    assert_eq!(s.issued, None);
}

// ---- H1 ----

#[test]
fn h1_unknown_becomes_live_then_merges() {
    let p = case_msg(1, &[1], 1, players());
    let s = run(&p, &Voter::Unknown, &ctx(), None);
    assert_eq!(s.voter, Some(live(Account::None)));
    let stored = s.case.clone().unwrap();
    assert_eq!(stored.month, Month::of(NOW));
    assert_eq!(stored.state.answer(), CaseAnswer::Counts);
    assert_eq!(s.answer.status, 200);
    assert_eq!(
        client(&p, &s.answer),
        Some(Confirmed::Case(CaseAnswer::Counts))
    );
}

#[test]
fn h1_unknown_over_the_new_voter_cap_is_429() {
    let p = case_msg(1, &[1], 1, players());
    let c = HubContext {
        new_voter_allowed: false,
        ..ctx()
    };
    let s = run(&p, &Voter::Unknown, &c, None);
    assert_eq!((s.answer.status, s.answer.retry_after), (429, Some(60)));
    no_writes(&s);
}

#[test]
fn h1_live_merges_and_keeps_the_month() {
    let old = StoredCase {
        state: CaseState::Open {
            seen: [tok(1)].into_iter().collect(),
            rules: 1,
            merged: Merged::One(players()),
        },
        month: Month {
            year: 2026,
            month: 1,
        },
    };
    let v = live(Account::None);
    let p = case_msg(1, &[1, 2], 1, Outcome::EMPTY);
    let s = step(hub_step(
        &verified(&p),
        &VoterRead {
            voter: &v,
            stored_cases: 3,
            case: Some(&old),
        },
        &ctx(),
        None,
    ));
    // A stored case is never refused by the cap (3 of 3 stored).
    assert_eq!(s.answer.status, 200);
    assert_eq!(s.voter, None);
    let new = s.case.unwrap();
    assert_eq!(new.month, old.month);
    assert_eq!(new.state.answer(), CaseAnswer::Empty);
    assert_eq!(
        client(&p, &s.answer),
        Some(Confirmed::Case(CaseAnswer::Empty))
    );
}

#[test]
fn h1_new_case_over_the_cap_is_403_and_stores_nothing() {
    let v = live(Account::None);
    for (stored, status) in [(2, 200), (3, 403), (4, 403)] {
        let p = case_msg(9, &[1], 1, players());
        let s = step(hub_step(
            &verified(&p),
            &VoterRead {
                voter: &v,
                stored_cases: stored,
                case: None,
            },
            &ctx(),
            None,
        ));
        assert_eq!(s.answer.status, status, "{stored}");
        if status == 403 {
            no_writes(&s);
        }
    }
    // An `over` message for a new case is a new case too.
    let over = Payload::Case(CaseMessage::over(CaseId([9; 16]), 1).unwrap());
    let s = step(hub_step(
        &verified(&over),
        &VoterRead {
            voter: &v,
            stored_cases: 3,
            case: None,
        },
        &ctx(),
        None,
    ));
    assert_eq!(s.answer.status, 403);
    // A cap of 0 is outside the contract (ruling R6); the crate keeps the voter unknown.
    let c = HubContext {
        max_cases: 0,
        ..ctx()
    };
    let s = run(&case_msg(1, &[1], 1, players()), &Voter::Unknown, &c, None);
    assert_eq!(s.answer.status, 403);
    no_writes(&s);
}

#[test]
fn h1_retired_is_410() {
    let s = run(
        &case_msg(1, &[1], 1, players()),
        &Voter::Retired,
        &ctx(),
        None,
    );
    assert_eq!(s.answer.status, 410);
    no_writes(&s);
}

#[test]
fn h1_over_answers_over() {
    let p = Payload::Case(CaseMessage::over(CaseId([1; 16]), 1).unwrap());
    let s = run(&p, &live(Account::None), &ctx(), None);
    assert_eq!(s.case.unwrap().state, CaseState::Over);
    assert_eq!(
        client(&p, &s.answer),
        Some(Confirmed::Case(CaseAnswer::Over))
    );
}

// ---- H2 ----

#[test]
fn h2_forget_in_every_state() {
    let p = Payload::Forget;
    let no_cap = HubContext {
        new_voter_allowed: false,
        max_cases: 0,
        ..ctx()
    };
    // unknown: becomes retired - no cap refuses a forget.
    let s = run(&p, &Voter::Unknown, &no_cap, None);
    assert_eq!(s.voter, Some(Voter::Retired));
    assert_eq!(
        client(&p, &s.answer),
        Some(Confirmed::Forget { deleted: 0 })
    );
    // live: deletes its cases, account and pending code; becomes retired.
    let v = live(pending(X, 77, NOW + 10));
    let s = step(hub_step(
        &verified(&p),
        &VoterRead {
            voter: &v,
            stored_cases: 5,
            case: None,
        },
        &no_cap,
        None,
    ));
    assert_eq!(s.voter, Some(Voter::Retired));
    assert!(s.delete_cases);
    assert_eq!(s.released, Some(Code::from_bits(77)));
    assert_eq!(
        client(&p, &s.answer),
        Some(Confirmed::Forget { deleted: 5 })
    );
    // retired: 200, deleted 0, nothing written.
    let s = run(&p, &Voter::Retired, &no_cap, None);
    no_writes(&s);
    assert_eq!(
        client(&p, &s.answer),
        Some(Confirmed::Forget { deleted: 0 })
    );
}

// ---- H3 ----

#[test]
fn h3_unknown_becomes_live_with_a_pending_code() {
    let p = Payload::Link(X);
    let s = run(&p, &Voter::Unknown, &ctx(), Some(&fresh(1234)));
    let code = Code::from_bits(1234);
    assert_eq!(s.voter, Some(live(pending(X, 1234, NOW + 599))));
    assert_eq!(s.issued, Some(code));
    assert_eq!(
        client(&p, &s.answer),
        Some(Confirmed::Link {
            code,
            url: "https://hub.example/confirm".into(),
            expires_in: 600
        })
    );
    let c = HubContext {
        new_voter_allowed: false,
        ..ctx()
    };
    let s = run(&p, &Voter::Unknown, &c, Some(&fresh(1234)));
    assert_eq!(s.answer.status, 429);
    no_writes(&s);
}

#[test]
fn h3_live_none_gets_a_code() {
    let p = Payload::Link(X);
    let s = run(&p, &live(Account::None), &ctx(), Some(&fresh(5)));
    assert_eq!(s.voter, Some(live(pending(X, 5, NOW + 599))));
    assert_eq!(s.released, None);
}

#[test]
fn h3_same_nonce_in_time_gives_the_same_code_with_the_time_left() {
    let p = Payload::Link(X);
    // Ruling R3 (revised): `until` is the last second in time; the time left is
    // `until - now + 1` - 600 at the issue, 1 at `until` - and C3 confirms every one.
    for (until, left) in [(NOW + 599, 600), (NOW + 1, 2), (NOW, 1), (NOW + 249, 250)] {
        let v = live(pending(X, 9, until));
        // No candidate needed: the same code again.
        let s = run(&p, &v, &ctx(), None);
        no_writes(&s);
        assert_eq!(
            client(&p, &s.answer),
            Some(Confirmed::Link {
                code: Code::from_bits(9),
                url: "https://hub.example/confirm".into(),
                expires_in: left
            })
        );
    }
}

#[test]
fn h3_repeated_link_around_until() {
    // Issued at NOW: in time up to NOW + 599. A repeated `link` at `until - 1`, `until`,
    // `until + 1` answers 2, 1, then a new code with 600 (the run-out one removed by (E3)).
    let p = Payload::Link(X);
    let issued = run(&p, &live(Account::None), &ctx(), Some(&fresh(9)));
    let v = issued.voter.expect("a pending attempt");
    let until = NOW + 599;
    assert_eq!(v, live(pending(X, 9, until)));
    let at = |now: u64| HubContext { now, ..ctx() };
    // Ruling R10 (the acceptor's check RC1): a repeat at a clock sample older than the issue
    // second answers the same code with at most the lifetime, and `until` is not moved.
    for (now, left) in [
        (NOW - 1000, 600),
        (NOW - 1, 600),
        (NOW, 600),
        (until - 1, 2),
        (until, 1),
    ] {
        let s = run(&p, &v, &at(now), None);
        no_writes(&s);
        assert_eq!(
            client(&p, &s.answer),
            Some(Confirmed::Link {
                code: Code::from_bits(9),
                url: "https://hub.example/confirm".into(),
                expires_in: left
            }),
            "{now}"
        );
    }
    let s = run(&p, &v, &at(until + 1), Some(&fresh(10)));
    assert_eq!(s.expired, Some(Code::from_bits(9)));
    assert_eq!(s.voter, Some(live(pending(X, 10, until + 1 + 599))));
    assert_eq!(
        client(&p, &s.answer),
        Some(Confirmed::Link {
            code: Code::from_bits(10),
            url: "https://hub.example/confirm".into(),
            expires_in: 600
        })
    );
}

#[test]
fn h3_another_nonce_replaces_the_code() {
    let p = Payload::Link(Y);
    let v = live(pending(X, 9, NOW + 100));
    let s = run(&p, &v, &ctx(), Some(&fresh(10)));
    assert_eq!(s.voter, Some(live(pending(Y, 10, NOW + 599))));
    assert_eq!(s.released, Some(Code::from_bits(9)));
    assert_eq!(s.issued, Some(Code::from_bits(10)));
    // The old value cannot be issued again while this voter still holds it.
    let mine = CodeCandidate {
        code: Code::from_bits(9),
        held_by: Some(c3_votes::voter_id(&KEY)),
    };
    assert_eq!(
        hub_step(&verified(&p), &read(&v), &ctx(), Some(&mine)),
        HubResult::DrawAgain
    );
}

#[test]
fn h3_run_out_attempt_is_cleaned_then_a_new_code() {
    // (E3): run out past `until` - removed before the row; then `none`: a new code.
    let p = Payload::Link(X);
    let v = live(pending(X, 9, NOW - 1));
    let s = run(&p, &v, &ctx(), Some(&fresh(11)));
    assert_eq!(s.expired, Some(Code::from_bits(9)));
    assert_eq!(s.released, None);
    assert_eq!(s.voter, Some(live(pending(X, 11, NOW + 599))));
    // A code value issued again after clean-up: the voter's own run-out value is free again.
    let own = CodeCandidate {
        code: Code::from_bits(9),
        held_by: Some(c3_votes::voter_id(&KEY)),
    };
    let s = run(&p, &v, &ctx(), Some(&own));
    assert_eq!(s.expired, Some(Code::from_bits(9)));
    assert_eq!(s.issued, Some(Code::from_bits(9)));
}

#[test]
fn h3_free_fails_closed_on_an_inconsistent_index() {
    let me = c3_votes::voter_id(&KEY);
    let p = Payload::Link(Y);
    let v = live(pending(X, 9, NOW + 100));
    // The index says this voter holds 5, but its account holds 9 and no (E3) removal took 5.
    let said_mine = CodeCandidate {
        code: Code::from_bits(5),
        held_by: Some(me),
    };
    for voter in [&v, &live(Account::None), &Voter::Unknown] {
        assert_eq!(
            hub_step(&verified(&p), &read(voter), &ctx(), Some(&said_mine)),
            HubResult::DrawAgain
        );
    }
    // (E3) removed 9 in this step, not 5: still not free.
    let run_out = live(pending(X, 9, NOW - 1));
    assert_eq!(
        hub_step(&verified(&p), &read(&run_out), &ctx(), Some(&said_mine)),
        HubResult::DrawAgain
    );
    // The index says nobody holds 9, but this voter's own in-time account holds it.
    let said_free = CodeCandidate {
        code: Code::from_bits(9),
        held_by: None,
    };
    assert_eq!(
        hub_step(&verified(&p), &read(&v), &ctx(), Some(&said_free)),
        HubResult::DrawAgain
    );
}

#[test]
fn h3_codes_held_by_another_voter_are_not_issued() {
    let p = Payload::Link(X);
    let other = CodeCandidate {
        code: Code::from_bits(3),
        held_by: Some(c3_votes::VoterId([1; 16])),
    };
    assert_eq!(
        hub_step(&verified(&p), &read(&Voter::Unknown), &ctx(), Some(&other)),
        HubResult::DrawAgain
    );
    assert_eq!(
        hub_step(&verified(&p), &read(&Voter::Unknown), &ctx(), None),
        HubResult::DrawAgain
    );
}

#[test]
fn h3_confirmed_is_409_retired_is_410() {
    let p = Payload::Link(X);
    let v = live(Account::Confirmed {
        account: AccountHash([7; 32]),
        nonce: Y,
    });
    let s = run(&p, &v, &ctx(), Some(&fresh(1)));
    assert_eq!(s.answer.status, 409);
    no_writes(&s);
    let s = run(&p, &Voter::Retired, &ctx(), Some(&fresh(1)));
    assert_eq!(s.answer.status, 410);
    no_writes(&s);
}

#[test]
fn e4_no_account_secret_answers_every_link_404() {
    let p = Payload::Link(X);
    let c = HubContext {
        account_secret: false,
        ..ctx()
    };
    for v in [
        Voter::Unknown,
        live(Account::None),
        live(pending(X, 1, NOW + 5)),
        Voter::Retired,
    ] {
        let s = run(&p, &v, &c, Some(&fresh(1)));
        assert_eq!(s.answer.status, 404, "{v:?}");
        no_writes(&s);
    }
    // Ruling R2: (E3)'s removal still happens under E4's `404`.
    let s = run(&p, &live(pending(X, 1, NOW - 1)), &c, Some(&fresh(1)));
    assert_eq!(s.answer.status, 404);
    assert_eq!(s.expired, Some(Code::from_bits(1)));
    assert_eq!(s.voter, Some(live(Account::None)));
    // Only `link`: `link_status` and `unlink` are answered by their rows.
    let s = run(&Payload::LinkStatus(X), &Voter::Unknown, &c, None);
    assert_eq!(s.answer.status, 200);
}

// ---- H4 ----

#[test]
fn h4_link_status_in_every_state() {
    let p = Payload::LinkStatus(X);
    let st = |v: &Voter| match client(&p, &run(&p, v, &ctx(), None).answer) {
        Some(Confirmed::LinkStatus(s)) => Some(s),
        _ => None,
    };
    assert_eq!(st(&Voter::Unknown), Some(LinkState::Gone));
    assert_eq!(st(&live(pending(X, 1, NOW + 1))), Some(LinkState::Pending));
    assert_eq!(st(&live(pending(X, 1, NOW))), Some(LinkState::Pending));
    assert_eq!(st(&live(pending(X, 1, NOW - 1))), Some(LinkState::Gone));
    assert_eq!(st(&live(pending(Y, 1, NOW + 9))), Some(LinkState::Gone));
    assert_eq!(st(&live(Account::None)), Some(LinkState::Gone));
    let conf = |n| {
        live(Account::Confirmed {
            account: AccountHash([1; 32]),
            nonce: n,
        })
    };
    assert_eq!(st(&conf(X)), Some(LinkState::Confirmed));
    assert_eq!(st(&conf(Y)), Some(LinkState::Gone));
    let s = run(&p, &Voter::Retired, &ctx(), None);
    assert_eq!(s.answer.status, 410);
    // The unknown voter stays unknown.
    no_writes(&run(&p, &Voter::Unknown, &ctx(), None));
}

// ---- H5 ----

#[test]
fn h5_unlink_in_every_state() {
    let p = Payload::Unlink;
    let s = run(&p, &Voter::Unknown, &ctx(), None);
    no_writes(&s);
    assert_eq!(client(&p, &s.answer), Some(Confirmed::Unlink));
    let s = run(&p, &live(pending(X, 4, NOW + 9)), &ctx(), None);
    assert_eq!(s.voter, Some(live(Account::None)));
    assert_eq!(s.released, Some(Code::from_bits(4)));
    assert_eq!(client(&p, &s.answer), Some(Confirmed::Unlink));
    let s = run(
        &p,
        &live(Account::Confirmed {
            account: AccountHash([1; 32]),
            nonce: X,
        }),
        &ctx(),
        None,
    );
    assert_eq!(s.voter, Some(live(Account::None)));
    let s = run(&p, &Voter::Retired, &ctx(), None);
    assert_eq!(s.answer.status, 410);
    no_writes(&s);
}

// ---- H6 ----

#[test]
fn h6_confirms_the_holder_in_time_only() {
    let hash = AccountHash([9; 32]);
    let code = Code::from_bits(0x12_3456_789a).written();
    let holder = live(pending(X, 0x12_3456_789a, NOW + 1));
    let s = h6_confirm(&code, hash, Some(&holder), NOW);
    assert_eq!(s.answer, H6Answer::Confirmed);
    assert_eq!(
        s.voter,
        Some(live(Account::Confirmed {
            account: hash,
            nonce: X
        }))
    );
    assert_eq!(s.released, Some(Code::from_bits(0x12_3456_789a)));
    // Typed without regard to case and the hyphen.
    let typed = code.replace('-', "").to_lowercase();
    assert_eq!(
        h6_confirm(&typed, hash, Some(&holder), NOW).answer,
        H6Answer::Confirmed
    );
    // In time at `until`, run out past it.
    assert_eq!(
        h6_confirm(&code, hash, Some(&holder), NOW + 1).answer,
        H6Answer::Confirmed
    );
    assert_eq!(
        h6_confirm(&code, hash, Some(&holder), NOW + 2),
        c3_votes::H6Step {
            voter: None,
            released: None,
            answer: H6Answer::NoSuchCode
        }
    );
    // Another value, no holder, a retired or unknown or confirmed holder: no such code.
    let other = Code::from_bits(1).written();
    assert_eq!(
        h6_confirm(&other, hash, Some(&holder), NOW).answer,
        H6Answer::NoSuchCode
    );
    for h in [
        None,
        Some(Voter::Retired),
        Some(Voter::Unknown),
        Some(live(Account::None)),
        Some(live(Account::Confirmed {
            account: hash,
            nonce: X,
        })),
    ] {
        let s = h6_confirm(&code, hash, h.as_ref(), NOW);
        assert_eq!(s.answer, H6Answer::NoSuchCode);
        assert_eq!(s.voter, None);
    }
}

#[test]
fn a_replaced_code_does_not_confirm() {
    // H3 with another nonce replaces code 9 by code 10; the old value no longer confirms.
    let v = live(pending(X, 9, NOW + 100));
    let s = run(&Payload::Link(Y), &v, &ctx(), Some(&fresh(10)));
    let after = s.voter.unwrap();
    let old = Code::from_bits(9).written();
    assert_eq!(
        h6_confirm(&old, AccountHash([1; 32]), Some(&after), NOW).answer,
        H6Answer::NoSuchCode
    );
    let new = Code::from_bits(10).written();
    assert_eq!(
        h6_confirm(&new, AccountHash([1; 32]), Some(&after), NOW).answer,
        H6Answer::Confirmed
    );
}

// ---- (E3) and the payload's 400 ----

#[test]
fn e3_clean_up_runs_before_a_refusal_after_the_signature() {
    let v = live(pending(X, 21, NOW - 1));
    // A malformed payload under a verified signature.
    let body = format!(
        "{{\"key\":\"{}\",\"payload\":\"nonsense\",\"sig\":\"{}\"}}",
        "42".repeat(32),
        "00".repeat(64)
    );
    let Checked::Verified(req) =
        check_request(body.as_bytes(), &Limits::V2, |_, _, _| true, |_| true)
    else {
        panic!()
    };
    let s = step(hub_step(&req, &read(&v), &ctx(), None));
    assert_eq!(s.answer.status, 400);
    assert_eq!(s.expired, Some(Code::from_bits(21)));
    assert_eq!(s.voter, Some(live(Account::None)));
    // A rules number the hub does not accept: the same.
    let p = case_msg(1, &[1], 9, players());
    let req = verified_rules(&p);
    let s = step(hub_step(&req, &read(&v), &ctx(), None));
    assert_eq!(s.answer.status, 400);
    assert_eq!(s.expired, Some(Code::from_bits(21)));
    // A forget of a voter with a run-out attempt: removed first, so nothing is "released".
    let s = run(&Payload::Forget, &v, &ctx(), None);
    assert_eq!(s.expired, Some(Code::from_bits(21)));
    assert_eq!(s.released, None);
    assert_eq!(s.voter, Some(Voter::Retired));
    // A case message over the cap: the clean-up happens before the cap.
    let s = step(hub_step(
        &verified(&case_msg(1, &[1], 1, players())),
        &VoterRead {
            voter: &v,
            stored_cases: 3,
            case: None,
        },
        &ctx(),
        None,
    ));
    assert_eq!(s.answer.status, 403);
    assert_eq!(s.expired, Some(Code::from_bits(21)));
    assert_eq!(s.case, None);
}

fn verified_rules(p: &Payload) -> Verified {
    let body = encode_body(&KEY, p, &[0; 64]);
    match check_request(&body, &Limits::V2, |_, _, _| true, |n| n <= 5) {
        Checked::Verified(v) => v,
        Checked::Refused(r) => panic!("{r:?}"),
    }
}

#[test]
fn a_refusal_before_the_signature_names_no_voter() {
    for body in [vec![b' '; 32769], b"{".to_vec()] {
        assert_eq!(
            check_request(&body, &Limits::V2, |_, _, _| true, |_| true).voter(),
            None
        );
    }
    let r = check_request(&[b' '; 32769], &Limits::V2, |_, _, _| true, |_| true);
    if let Checked::Refused(r) = r {
        assert_eq!(Answer::refusal(&r).status, 413);
    }
}

/// The hub's state, after any sequence of case messages through `hub_step`, is the merge's -
/// the rows add nothing to it.
#[test]
fn h1_sequence_equals_the_merge() {
    let msgs = [
        case_msg(1, &[1], 1, players()),
        case_msg(1, &[1, 2], 1, Outcome::EMPTY),
        case_msg(1, &[2], 2, players()),
        case_msg(1, &[1, 2], 2, players()),
    ];
    let mut voter = Voter::Unknown;
    let mut stored: Option<StoredCase> = None;
    let mut count = 0;
    let mut direct: Option<CaseState> = None;
    for p in &msgs {
        let s = step(hub_step(
            &verified(p),
            &VoterRead {
                voter: &voter,
                stored_cases: count,
                case: stored.as_ref(),
            },
            &ctx(),
            None,
        ));
        if let Some(v) = s.voter {
            voter = v;
        }
        if stored.is_none() {
            count += 1;
        }
        stored = s.case;
        let Payload::Case(m) = p else { panic!() };
        direct = Some(c3_votes::merge_message(direct.as_ref(), m, &Limits::V2));
        assert_eq!(stored.as_ref().map(|s| &s.state), direct.as_ref());
    }
    let seen: BTreeSet<Token> = [tok(1), tok(2)].into_iter().collect();
    assert_eq!(
        direct,
        Some(CaseState::Open {
            seen,
            rules: 2,
            merged: Merged::One(players())
        })
    );
}
