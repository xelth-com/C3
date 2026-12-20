//! `rows::on_answer` against every vector of `answers.json` (section 7, "What C3 does with an
//! answer"): each answer is sorted by `c3_votes::classify` and handled in the column of its
//! request - a case message (row C3) or `forget` (row C5); the GitHub requests have no column in
//! this client (ruling R23), their rows are checked only.

mod common;

use c3_votes::{classify, AnswerClass, Limits, Name, RequestKind, VoterId};
use c3_votes_client::rows::{
    on_answer, stops, By, Exit, FileNow, FileStep, KeyRef, KeyStep, Next, Reaction, Sent, Slot,
};
use common::{corpus, s, unhex};
use serde_json::Value;

const NOW: u64 = 1_800_000_000;

fn key() -> KeyRef {
    KeyRef {
        voter: VoterId([7; 16]),
        intake: "https://hub.example/".into(),
    }
}

fn row(c: &AnswerClass) -> &'static str {
    match c {
        AnswerClass::Confirmed(_) => "confirmed",
        AnswerClass::Gone => "410",
        AnswerClass::RefusedForGood(_) => "refused-for-good",
        AnswerClass::Conflict => "409",
        AnswerClass::NotFound => "404",
        AnswerClass::TooMany { .. } => "429",
        AnswerClass::Other => "anything-else",
    }
}

fn kind(k: &str) -> RequestKind {
    match k {
        "case" => RequestKind::Case,
        "forget" => RequestKind::Forget,
        "link" => RequestKind::Link,
        "link_status" => RequestKind::LinkStatus,
        "unlink" => RequestKind::Unlink,
        other => panic!("kind {other}"),
    }
}

/// The case column of section 7's table, for a queued file with no `.ok` beside it.
fn case_column(r: &str, delay: Option<u64>) -> Reaction {
    let (file, key) = match r {
        "confirmed" => (FileStep::RenameOk, None),
        "410" => (FileStep::Keep, Some(KeyStep::C7(key()))),
        "refused-for-good" => (FileStep::DueAt(NOW + 86_400), None),
        "429" => (FileStep::DueAt(NOW + delay.unwrap()), None),
        "409" | "404" | "anything-else" => (FileStep::Keep, None),
        other => panic!("row {other}"),
    };
    Reaction {
        file: Some(file),
        key,
        exit: None,
    }
}

/// The `forget` column: confirmed - `drop(k)`; everything else (`410` too) - the file stays, and
/// the command C4 ends nonzero; a sender never changes its run's exit code (section 7).
fn forget_column(r: &str, by: By) -> Reaction {
    match r {
        "confirmed" => Reaction {
            file: None,
            key: Some(KeyStep::Drop(key())),
            exit: None,
        },
        _ => Reaction {
            file: None,
            key: None,
            exit: (by == By::C4).then_some(Exit::Nonzero),
        },
    }
}

#[test]
fn every_answer_in_its_column() {
    let a = corpus(c3_votes::vectors::ANSWERS);
    let vectors = a["vectors"].as_array().unwrap();
    let mut counted = [0usize; 3];
    for v in vectors {
        let name = s(v, "name");
        let req = &v["request"];
        let k = kind(s(req, "kind"));
        let sent = Name::from_hex(s(req, "name")).unwrap();
        let status = v["status"].as_u64().map(|x| x as u16);
        let body: Vec<u8> = match (&v["body"], v.get("body_hex")) {
            (Value::String(b), _) => b.as_bytes().to_vec(),
            (_, Some(Value::String(h))) => unhex(h),
            _ => Vec::new(),
        };
        let retry_after = v
            .get("headers")
            .and_then(|h| h.get("Retry-After"))
            .and_then(Value::as_str);
        let class = classify(
            k,
            &sent,
            status,
            &body,
            retry_after.map(str::as_bytes),
            &Limits::V2,
        );
        let e = &v["expect"];
        let want_row = s(e, "row");
        assert_eq!(row(&class), want_row, "{name}");
        assert_eq!(
            matches!(class, AnswerClass::Confirmed(_)),
            e["confirmed"].as_bool().unwrap(),
            "{name}"
        );
        let delay = e.get("delay").and_then(Value::as_u64);
        if let AnswerClass::TooMany { delay: d } = class {
            assert_eq!(Some(d), delay, "{name}");
        }
        let queued = FileNow {
            queued: Slot::Message,
            ok: Slot::Absent,
        };
        match k {
            RequestKind::Case => {
                let got = on_answer(&Sent::Case(key()), &class, NOW, queued);
                assert_eq!(got, case_column(want_row, delay), "{name}");
                // R13: the sender stops at the first no-answer, 503 or 429; R28: after a 410
                let stop = matches!(status, None | Some(503) | Some(429) | Some(410));
                assert_eq!(stops(status) == Next::Stop, stop, "{name}");
                counted[0] += 1;
            }
            RequestKind::Forget => {
                for by in [By::C4, By::Sender] {
                    let got = on_answer(&Sent::Forget(key(), by), &class, NOW, queued);
                    assert_eq!(got, forget_column(want_row, by), "{name} {by:?}");
                }
                counted[1] += 1;
            }
            _ => counted[2] += 1,
        }
    }
    assert_eq!(counted.iter().sum::<usize>(), vectors.len());
    assert!(counted[0] >= 70 && counted[1] >= 20, "{counted:?}");
}

// Section 4: "An answer that comes for a file that is gone, or whose .ok is already there, changes
// no message file except that a leftover queued file of that name is removed; a new due time is
// written only into a queued file that is still there. ... a 410 goes to C7 for the key that
// signed the request, whatever became of the file."
#[test]
fn an_answer_for_a_file_that_is_gone_or_acknowledged() {
    let classes = [
        AnswerClass::Gone,
        AnswerClass::RefusedForGood(400),
        AnswerClass::TooMany { delay: 5 },
        AnswerClass::Other,
        AnswerClass::Conflict,
        AnswerClass::NotFound,
    ];
    for c in &classes {
        let gone = on_answer(&Sent::Case(key()), c, NOW, FileNow::default());
        assert_eq!(gone.file, Some(FileStep::Keep), "{c:?}");
        let pair = on_answer(
            &Sent::Case(key()),
            c,
            NOW,
            FileNow {
                queued: Slot::Message,
                ok: Slot::Message,
            },
        );
        assert_eq!(pair.file, Some(FileStep::RemoveQueued), "{c:?}");
        let only_ok = on_answer(
            &Sent::Case(key()),
            c,
            NOW,
            FileNow {
                queued: Slot::Absent,
                ok: Slot::Message,
            },
        );
        assert_eq!(only_ok.file, Some(FileStep::Keep), "{c:?}");
        for r in [gone, pair, only_ok] {
            assert_eq!(
                r.key,
                (*c == AnswerClass::Gone).then(|| KeyStep::C7(key())),
                "{c:?}"
            );
            assert_eq!(r.exit, None, "a sender never changes its run's exit code");
        }
    }
}

// R44 (F07-1, F47-5, F49-2): the queued file is acted on only while it is a message - beside an `.ok`
// that is a message it goes (E10), beside one that cannot be read it stays as it is, and an `.ok`
// that is no message has no authority; a `410` goes to C7 whatever the slots are.
#[test]
fn r44_an_answer_on_the_four_slots() {
    use Slot::{Absent, Message, NoMessage, Unreadable};
    let classes = [
        AnswerClass::Confirmed(c3_votes::Confirmed::Case(c3_votes::CaseAnswer::Counts)),
        AnswerClass::Gone,
        AnswerClass::RefusedForGood(403),
        AnswerClass::TooMany { delay: 5 },
        AnswerClass::Other,
        AnswerClass::Conflict,
        AnswerClass::NotFound,
    ];
    let slots = [Absent, Unreadable, NoMessage, Message];
    for c in &classes {
        let wanted = on_answer(
            &Sent::Case(key()),
            c,
            NOW,
            FileNow {
                queued: Message,
                ok: Absent,
            },
        );
        for queued in slots {
            for ok in slots {
                let got = on_answer(&Sent::Case(key()), c, NOW, FileNow { queued, ok });
                let file = match (queued, ok) {
                    (Message, Message) => Some(FileStep::RemoveQueued),
                    (Message, Absent | NoMessage) => wanted.file,
                    _ => Some(FileStep::Keep),
                };
                assert_eq!(got.file, file, "{c:?} {queued:?} {ok:?}");
                assert_eq!(got.key, wanted.key, "{c:?} {queued:?} {ok:?}");
            }
        }
    }
}
