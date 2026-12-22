//! The GitHub requests (`c3_votes_client::github`) against `vectors/github.json`, written from the
//! contract and the rulings R49-R51 by a second hand that does not read this crate; and what the
//! vectors' words cannot say: what a refusal carries, and that `allowed` has no conditions of its own.

mod common;

use c3_votes::{
    classify, Answer, AnswerClass, CaseAnswer, Code, Confirmed, Limits, LinkState, Name,
    RequestKind,
};
use c3_votes_client::github::{after, c6, After, Ask, Refused, Says, Turn, Turns, C6, TURN};
use c3_votes_client::rows::*;
use common::s;
use serde_json::Value;

const INTAKE: &str = "https://intake.example/c3";
const ELSEWHERE: &str = "https://elsewhere.example/c3";
const NAME: Name = Name([7; 32]);

/// The vectors of one part of the file, exactly as many as it was written with (R58).
fn vectors(part: &str) -> Vec<Value> {
    let count = match part {
        "c6" => 240,
        "after" => 32,
        "turns" => 23,
        _ => panic!("part {part}"),
    };
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/vectors/github.json");
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let all: Value = serde_json::from_str(&text).unwrap();
    let found = all[part].as_array().unwrap().clone();
    assert_eq!(found.len(), count, "{part}");
    found
}

/// Runs every vector through `got` and fails with the list of those that disagree.
fn each(vectors: &[Value], got: impl Fn(&Value) -> String, want: impl Fn(&Value) -> String) {
    let wrong: Vec<String> = (vectors.iter())
        .filter(|v| got(v) != want(v))
        .map(|v| format!("{}: code {}, vector {}", s(v, "id"), got(v), want(v)))
        .collect();
    assert!(wrong.is_empty(), "{} disagree:\n{wrong:#?}", wrong.len());
}

fn key(intake: &str) -> KeyRef {
    KeyRef {
        voter: c3_votes::VoterId([1; 16]),
        intake: intake.into(),
    }
}

fn run_word(why: NotAllowed) -> &'static str {
    match why {
        NotAllowed::BuildOff => "build_off",
        NotAllowed::Child => "child",
        NotAllowed::ReviewerWorktree => "reviewer_worktree",
        NotAllowed::Plugin => "plugin",
        NotAllowed::TelemetryOff => "telemetry_off",
        NotAllowed::NoNotice => "no_notice",
    }
}

fn facts(v: &Value) -> RunFacts {
    RunFacts {
        build_on: v["build_on"].as_bool().unwrap(),
        telemetry_on: v["telemetry_on"].as_bool().unwrap(),
        notice_level: v["notice_level"]
            .as_u64()
            .map(|l| u32::try_from(l).unwrap()),
        context: match s(v, "context") {
            "run" => RunContext::Run,
            "child" => RunContext::Child,
            "reviewer_worktree" => RunContext::ReviewerWorktree,
            "plugin" => RunContext::Plugin,
            c => panic!("context {c}"),
        },
    }
}

fn c6_word(view: &KeyView, facts: &RunFacts) -> String {
    match c6(view, facts, INTAKE) {
        C6::Make => "make".into(),
        C6::Go(k) => {
            assert_eq!(k, key(INTAKE));
            "go".into()
        }
        C6::Refused(why) => format!(
            "refused:{}",
            match why {
                Refused::Retiring => "retiring",
                Refused::Run(why) => run_word(why),
                Refused::KeyUnusable => "key_unusable",
                Refused::OtherIntake(theirs) => {
                    assert_eq!(theirs, ELSEWHERE);
                    "other_intake"
                }
            }
        ),
    }
}

#[test]
fn row_c6_is_the_vectors() {
    let all = vectors("c6");
    let want = |v: &Value| s(v, "expect").to_string();
    let view = |v: &Value| match s(v, "state") {
        "none" => KeyView::None,
        "active" => KeyView::Active(key(INTAKE)),
        "active_other_intake" => KeyView::Active(key(ELSEWHERE)),
        "retiring" => KeyView::Retiring(key(INTAKE)),
        "key_unusable" => KeyView::NoKey(KeyFileName::Active),
        w => panic!("state {w}"),
    };
    each(&all, |v| c6_word(&view(v), &facts(v)), want);
    // a read that did not get the lock is a failed one, as a file that holds no key (E1, R12)
    let unusable: Vec<Value> = (all.iter())
        .filter(|v| s(v, "state") == "key_unusable")
        .cloned()
        .collect();
    each(&unusable, |v| c6_word(&KeyView::Failed, &facts(v)), want);
}

// R49: one decision - a run is allowed exactly when no reason is given, and C6 gives that reason.
#[test]
fn the_reason_is_that_of_allowed() {
    for v in vectors("c6") {
        let f = facts(&v);
        assert_eq!(allowed(&f), not_allowed(&f).is_none());
        let row = c6(&KeyView::None, &f, INTAKE);
        match not_allowed(&f) {
            Some(why) => assert_eq!(row, C6::Refused(Refused::Run(why))),
            None => assert_eq!(row, C6::Make),
        }
    }
}

const ON: RunFacts = RunFacts {
    build_on: true,
    telemetry_on: true,
    notice_level: Some(2),
    context: RunContext::Run,
};

// R49 (6), R12: a retiring file that holds no key, or cannot be read, is no deletion on its way that a
// command could name a key of: the file cannot be used, whatever the active one beside it holds.
#[test]
fn a_retiring_file_without_a_key_is_an_unusable_one() {
    let mine = encode_key_file(&[1; 32], INTAKE).unwrap();
    for retiring in [FileRead::Bytes(b"no key\n".to_vec()), FileRead::Unreadable] {
        for active in [FileRead::Absent, FileRead::Bytes(mine.clone())] {
            let view = key_view(true, &retiring, &active);
            assert_eq!(view, KeyView::NoKey(KeyFileName::Retiring));
            let refused = C6::Refused(Refused::KeyUnusable);
            assert_eq!(c6(&view, &ON, INTAKE), refused);
        }
    }
}

// R18, R32: a level of 2 OR MORE; section 1, "usable": white space at the ends and slashes at the end of
// an intake's address make no other intake.
#[test]
fn a_later_notice_and_another_spelling_of_the_intake_go() {
    let later = RunFacts {
        notice_level: Some(3),
        ..ON
    };
    let active = |intake: &str| KeyView::Active(key(intake));
    assert_eq!(c6(&active(INTAKE), &later, INTAKE), C6::Go(key(INTAKE)));
    assert_eq!(c6(&KeyView::None, &later, INTAKE), C6::Make);
    for other in [
        format!("{INTAKE}/"),
        format!(" {INTAKE}\t"),
        format!(" {INTAKE}// "),
    ] {
        assert_eq!(c6(&active(&other), &ON, INTAKE), C6::Go(key(&other)));
        assert_eq!(c6(&active(INTAKE), &ON, &other), C6::Go(key(INTAKE)));
    }
}

fn ask(word: &str) -> (Ask, RequestKind) {
    match word {
        "link" => (Ask::Link, RequestKind::Link),
        "link_status" => (Ask::LinkStatus, RequestKind::LinkStatus),
        "unlink" => (Ask::Unlink, RequestKind::Unlink),
        w => panic!("request {w}"),
    }
}

/// The class of an answer, sorted by the accepted crate from what a hub sends.
fn class(kind: RequestKind, word: &str) -> Vec<AnswerClass> {
    let of = |status: Option<u16>, body: &[u8]| {
        classify(kind, &NAME, status, body, Some(b"60"), &Limits::V2)
    };
    let state = |state| Answer::link_status(&NAME, state).body;
    let confirmed = match (kind, word) {
        (RequestKind::Link, "confirmed") => {
            Answer::link(&NAME, &Code::from_bits(1), "https://hub.example/arena", 600).body
        }
        (RequestKind::Unlink, "confirmed") => Answer::unlink(&NAME).body,
        (RequestKind::LinkStatus, "confirmed:pending") => state(LinkState::Pending),
        (RequestKind::LinkStatus, "confirmed:confirmed") => state(LinkState::Confirmed),
        (RequestKind::LinkStatus, "confirmed:gone") => state(LinkState::Gone),
        // another status, no answer, a 200 that is not confirmed
        (_, "else") => {
            return vec![of(Some(503), b""), of(None, b""), of(Some(200), b"{}")];
        }
        (_, status) => return vec![of(Some(status.parse().unwrap()), b"{\"ok\":false}")],
    };
    let class = of(Some(200), &confirmed);
    assert!(matches!(class, AnswerClass::Confirmed(_)), "{class:?}");
    vec![class]
}

fn end_word(says: Says) -> String {
    let word = match says {
        Says::Confirmed => "confirmed",
        Says::AlreadyConfirmed => "already_confirmed",
        Says::Gone => "gone",
        Says::NotOffered => "not_offered",
        Says::TryLater => "try_later",
        Says::RefusedForGood => "refused_for_good",
        Says::NotConfirmed => "not_confirmed",
        Says::Unlinked => "unlinked",
    };
    format!("{}:{word}", i32::from(!says.zero()))
}

/// What is done after an answer; every spelling of `word` must give the same.
fn after_word(request: &str, word: &str) -> String {
    let (ask, kind) = ask(request);
    let mut words: Vec<String> = (class(kind, word).iter())
        .map(|class| match after(ask, class) {
            After::Turns {
                code,
                url,
                expires_in,
            } => {
                assert_eq!(code, Code::from_bits(1));
                assert_eq!(
                    (url.as_str(), expires_in),
                    ("https://hub.example/arena", 600)
                );
                "turns".into()
            }
            After::Again => "again".into(),
            After::Retire => "retire".into(),
            After::End(says) => format!("end:{}", end_word(says)),
        })
        .collect();
    words.dedup();
    words.join(" and ")
}

#[test]
fn the_column_of_the_table_is_the_vectors() {
    let got = |v: &Value| after_word(s(v, "request"), s(v, "answer"));
    each(&vectors("after"), got, |v| s(v, "expect").into());
}

// A confirmed answer to another kind of request is "anything else": every request against every one.
#[test]
fn an_answer_of_another_kind_confirms_nothing() {
    let all = [
        (
            Some(Ask::Link),
            Confirmed::Link {
                code: Code::from_bits(1),
                url: "https://hub.example/arena".into(),
                expires_in: 600,
            },
        ),
        (
            Some(Ask::LinkStatus),
            Confirmed::LinkStatus(LinkState::Pending),
        ),
        (
            Some(Ask::LinkStatus),
            Confirmed::LinkStatus(LinkState::Confirmed),
        ),
        (
            Some(Ask::LinkStatus),
            Confirmed::LinkStatus(LinkState::Gone),
        ),
        (Some(Ask::Unlink), Confirmed::Unlink),
        (None, Confirmed::Case(CaseAnswer::Counts)),
        (None, Confirmed::Forget { deleted: 1 }),
    ];
    let mut pairs = 0;
    for (ask, anything_else) in [
        (Ask::Link, After::End(Says::NotConfirmed)),
        (Ask::LinkStatus, After::Again),
        (Ask::Unlink, After::End(Says::NotConfirmed)),
    ] {
        for (_, other) in all.iter().filter(|(of, _)| *of != Some(ask)) {
            let class = AnswerClass::Confirmed(other.clone());
            assert_eq!(after(ask, &class), anything_else, "{ask:?}: {other:?}");
            pairs += 1;
        }
    }
    assert_eq!(pairs, 6 + 4 + 6);
}

/// The turns over a vector's answers, the clock being the test's: `<asked> <end>`.
fn walk(answers: &[Value]) -> String {
    let (mut turns, mut clock, mut next) = (Turns::default(), 0, answers.iter());
    let end = loop {
        clock += TURN;
        if turns.turn(clock) == Turn::TimedOut {
            break "1:timeout".to_string();
        }
        let answer = next.next().expect("an answer for every question");
        clock += answer["latency"].as_u64().unwrap();
        match after_word("link_status", s(answer, "answer")).as_str() {
            "again" => {}
            word => break word.trim_start_matches("end:").to_string(),
        }
    };
    format!("{} {end}", turns.asked())
}

#[test]
fn the_turns_are_the_vectors() {
    let got = |v: &Value| walk(v["answers"].as_array().unwrap());
    let want = |v: &Value| format!("{} {}", v["expect"]["asked"], s(&v["expect"], "end"));
    each(&vectors("turns"), got, want);
}
