//! Every line of [`super::lines`] word for word, the question, how lines are joined and said once, and
//! that the code of the deletions and of the votes' client holds no other sentence.

use std::path::{Path, PathBuf};

use c3_votes_client::github::{Ask, Says};
use c3_votes_client::rows::{NotAllowed, Slot};

use super::deletion::{Change, Fault, Phase, Plan, Record, RecordSlot, Refs, Refusal, Salt};
use super::lines::*;

const RECORD: &str = "forget-pending.json";

fn at(name: &str) -> PathBuf {
    Path::new("D").join(name)
}

fn shown(name: &str) -> String {
    at(name).display().to_string()
}

/// How a command says a line, without its hints.
fn said(line: Line) -> String {
    let mut s = Said::default();
    s.say(line);
    s.lines.remove(0)
}

/// The hints a command ends with after `line`.
fn hinted(line: Line) -> Vec<String> {
    let mut s = Said::default();
    s.say(line);
    s.end();
    s.lines.split_off(1)
}

fn refused(why: Why) -> Line {
    Line::Refused {
        dir: "D".into(),
        why,
    }
}

fn changed(change: Change) -> Why {
    Why::Changed(Box::new(change))
}

fn status(status: u16, words: &str) -> Heard {
    Heard::Status(status, words.into())
}

fn asked(heard: Heard, confirmed: bool) -> Line {
    Line::Asked {
        instance: "X".into(),
        reference: "T-1".into(),
        intake: "I".into(),
        heard,
        confirmed,
    }
}

fn sent(heard: Heard, confirmed: bool, act: Act, signer: Option<Signer>) -> Line {
    Line::Sent {
        name: "n".into(),
        intake: "I".into(),
        heard,
        confirmed,
        act,
        signer,
    }
}

fn forget(heard: Heard, confirmed: Option<(u64, Dropped)>) -> Line {
    Line::Forget {
        name: "n".into(),
        intake: "I".into(),
        heard,
        confirmed,
    }
}

fn record(reference: &str, duty: bool) -> RecordSlot {
    RecordSlot::Is(Record {
        instance_id: "X".into(),
        public_ref: reference.into(),
        since: "S".into(),
        attempts: 1,
        last_error: String::new(),
        phase: Phase::Pending,
        duty,
    })
}

// ------------------------------------------------------------- the deletion of events and complaints

// del-1, one for each reason.
#[test]
fn a_refusal_names_its_reason() {
    let (rec, salt, refs) = (shown(RECORD), shown("salt"), shown("refs.ndjson"));
    let whys = [
        (
            Why::Plan(Refusal::Record(Fault::Unreadable("e".into()))),
            format!("the deletion record {rec} cannot be read (e)"),
        ),
        (
            Why::Plan(Refusal::Record(Fault::NoRecord("e".into()))),
            format!("the deletion record {rec} holds no record (e)"),
        ),
        (
            Why::Plan(Refusal::Salt("e".into())),
            format!("the salt {salt} cannot be read (e)"),
        ),
        (
            Why::Plan(Refusal::References(Some("e".into()))),
            format!("the references {refs} cannot be read (e)"),
        ),
        (
            Why::Plan(Refusal::References(None)),
            format!("no line of {refs} holds a reference"),
        ),
        (
            Why::Plan(Refusal::TwoInstances {
                record: "X".into(),
                salt: "Y".into(),
            }),
            "the record names X, the salt Y".into(),
        ),
        (
            Why::Plan(Refusal::NoInstance),
            "there is no instance here to name in a DELETE".into(),
        ),
        (
            Why::Plan(Refusal::Address("the address's reason".into())),
            "the address's reason".into(),
        ),
        (
            changed(Change::Record(RecordSlot::Absent, record("T-1", true))),
            format!("the deletion record {rec} was absent at the first look and is \"pending\" for X with T-1 since S, the local files owed under the locks"),
        ),
        (
            changed(Change::Record(
                record("", false),
                RecordSlot::Unread(Fault::Unreadable("e".into())),
            )),
            format!("the deletion record {rec} was \"pending\" for X with no reference since S, the local files not owed at the first look and is unread under the locks"),
        ),
        (
            changed(Change::Salt(Salt::Names("X".into()), Salt::Blank)),
            format!("the salt {salt} was that of instance X at the first look and is blank under the locks"),
        ),
        (
            changed(Change::Refs(Refs::Newest("T-1".into()), Refs::Damaged)),
            format!("the last reference in {refs} was T-1 at the first look and is in no line under the locks"),
        ),
        (
            Why::LockHeld { path: "L".into(), secs: 15 },
            "the lock L was held for 15 s".into(),
        ),
        (
            Why::LockFailed { path: "L".into(), e: "e".into() },
            "the lock L could not be taken (e)".into(),
        ),
        (
            Why::MarkerNotWritten { path: "M".into(), e: "e".into() },
            "the marker M could not be written (e)".into(),
        ),
        (
            Why::RecordNotWritten { e: "e".into() },
            format!("the record {rec} could not be written (e)"),
        ),
    ];
    for (why, words) in whys {
        assert_eq!(
            said(refused(why)),
            format!("codex-telemetry: refused: {words}; no deletion of events and complaints was asked for, and nothing of their salt, spool and references removed.")
        );
    }
}

// del-2.
#[test]
fn a_delete_says_what_was_heard() {
    let start = "codex-telemetry: DELETE of instance X with T-1 at I:";
    for (line, end) in [
        (asked(status(200, ""), true), "HTTP 200, confirmed."),
        (
            asked(status(404, "unknown"), false),
            "HTTP 404: unknown, not confirmed.",
        ),
        (
            asked(Heard::Nothing("e".into()), false),
            "no answer (e), not confirmed.",
        ),
    ] {
        assert_eq!(said(line), format!("{start} {end}"));
    }
}

// del-3.
#[test]
fn a_removal_names_what_was_removed() {
    let removed = |names: &[&str], way_out, kept| Line::Removed {
        names: names.iter().map(|n| n.to_string()).collect(),
        way_out,
        kept,
    };
    for (line, words) in [
        (removed(&["a", "b"], false, None), "removed here: a, b."),
        (
            removed(&["a"], true, None),
            "removed here without the intake's confirmation, as --local asks: a.",
        ),
        (
            removed(&[], false, Some("R".into())),
            "removed here: nothing; the record R of a pending deletion was kept.",
        ),
    ] {
        assert_eq!(said(line), format!("codex-telemetry: {words}"));
    }
}

// del-4, one for each reason.
#[test]
fn a_stop_says_where_and_what_is_left() {
    let e = || ("F".into(), "e".into());
    let stops = [
        (Stop::Read(e().0, e().1), "F cannot be read (e)"),
        (Stop::List(e().0, e().1), "F cannot be listed (e)"),
        (Stop::Write(e().0, e().1), "F cannot be written (e)"),
        (Stop::Remove(e().0, e().1), "F cannot be removed (e)"),
        (
            Stop::TwoInstances {
                record: String::new(),
                salt: "Y".into(),
            },
            "the record names no instance, the salt Y",
        ),
    ];
    for (why, words) in stops {
        let line = Line::Stopped {
            why,
            removed: vec!["a".into()],
            record: Left::As("R".into(), Phase::Cleaning),
        };
        assert_eq!(
            said(line),
            format!("codex-telemetry: stopped: {words}; removed before that: a; this run left the record R as \"cleaning\".")
        );
    }
    let kept = Line::Stopped {
        why: Stop::Read(e().0, e().1),
        removed: Vec::new(),
        record: Left::Kept("R".into()),
    };
    assert_eq!(
        said(kept),
        "codex-telemetry: stopped: F cannot be read (e); removed before that: nothing; the record R was kept."
    );
}

// del-5, del-6, del-7.
#[test]
fn a_run_that_asks_nothing_says_so() {
    let nothing = |confirmed: Option<&str>, unused| Line::AskedNothing {
        confirmed: confirmed.map(str::to_string),
        unused,
    };
    let start = "about events and complaints this run asked the intake nothing";
    let says = "the record says it confirmed the deletion of instance X";
    for (line, words) in [
        (Line::NoReference, "this run found no instance with a reference of a delivered complaint, so it asks for no deletion of events and complaints.".to_string()),
        (nothing(None, false), format!("{start}.")),
        (nothing(Some("X"), false), format!("{start}: {says}.")),
        (nothing(Some("X"), true), format!("{start}: {says}; the reference given was not used.")),
        (Line::AnsweredNo, "nothing was asked and nothing removed.".to_string()),
    ] {
        assert_eq!(said(line), format!("codex-telemetry: {words}"));
    }
}

// ------------------------------------------------------------------------------------ the votes

// forget-1 to forget-5.
#[test]
fn a_forget_of_the_votes_in_words() {
    let none = |intake: Option<&str>, why| Line::NoForget {
        intake: intake.map(str::to_string),
        why,
    };
    let stopped = Dropped::Stopped {
        path: "K".into(),
        e: "e".into(),
    };
    for (line, words) in [
        (Line::NoKey, "there is no key here; what a lost key sent stays at the hub as it is: C3 cannot delete it."),
        (Line::LostFiles { n: 2, dir: "M".into() }, "2 file(s) under M when this run read the keys; it removed none of them."),
        (forget(status(500, "w"), None), "forget n at I: HTTP 500: w, not confirmed"),
        (forget(Heard::Nothing("e".into()), None), "forget n at I: no answer (e), not confirmed"),
        (forget(status(200, ""), Some((3, Dropped::Removed))), "forget n at I: HTTP 200, confirmed, 3 case(s) deleted; this run removed the key and its messages here"),
        (forget(status(200, ""), Some((0, Dropped::NotRetiring))), "forget n at I: HTTP 200, confirmed, 0 case(s) deleted; the key was not the retiring one any more, this run removed nothing"),
        (forget(status(200, ""), Some((1, stopped))), "forget n at I: HTTP 200, confirmed, 1 case(s) deleted; the removal of the key and its messages stopped (K: e)"),
        (none(Some("I"), NoForget::NoTime { secs: 10 }), "this step asked no forget at I: too little of the 10 s of a run was left"),
        (none(None, NoForget::KeyUnread("e".into())), "this step asked no forget: the key could not be read (e)"),
        (none(Some("I"), NoForget::NotRetired("e".into())), "this step asked no forget at I: this run could not confirm that the key is retired (e)"),
        (none(None, NoForget::NotRetiring), "this step asked no forget: the key was not the retiring one any more"),
        (Line::StillAKey { rounds: 8 }, "after 8 rounds there was still a key here."),
    ] {
        assert_eq!(said(line), format!("arena votes: {words}"));
    }
}

// send-1: each act, and what became of a key the hub refused.
#[test]
fn an_answer_to_a_message_is_one_clause() {
    let left = |queued, ok| Act::Left { queued, ok };
    let acts = [
        (Act::RenamedOk, "renamed to .ok"),
        (
            Act::DueSet(1_800_000_000),
            "due set to 2027-01-15 08:00 UTC",
        ),
        (Act::QueuedRemoved, "the queued copy removed"),
        (Act::Gone, "its file was gone"),
        (
            left(Slot::Message, Slot::Absent),
            "left: a message, .ok absent",
        ),
        (
            left(Slot::NoMessage, Slot::Unreadable),
            "left: no message, .ok unread",
        ),
        (
            Act::Failed(Box::new(Act::RenamedOk), "e".into()),
            "renamed to .ok failed (e)",
        ),
        (Act::NoLock("e".into()), "the lock was not got (e)"),
    ];
    for (act, words) in acts {
        assert_eq!(
            said(sent(status(503, ""), false, act, None)),
            format!("arena votes: n at I: HTTP 503, not confirmed; {words}")
        );
    }
    for (signer, words) in [
        (Signer::Retired, "the key that signed it was retired here"),
        (
            Signer::NotHere,
            "the key that signed it was not the one here any more",
        ),
        (
            Signer::NotRetired("e".into()),
            "this run could not confirm that the key that signed it is retired (e)",
        ),
    ] {
        assert_eq!(
            said(sent(status(410, ""), false, Act::Gone, Some(signer))),
            format!("arena votes: n at I: HTTP 410, not confirmed; its file was gone; {words}")
        );
    }
    assert_eq!(
        said(sent(status(200, ""), true, Act::RenamedOk, None)),
        "arena votes: n at I: HTTP 200, confirmed; renamed to .ok"
    );
}

// send-2 to send-7, mark-1 to mark-4.
#[test]
fn the_other_clauses_of_a_run() {
    let unmade = |what| Line::Unmade { n: 2, what };
    for (line, words) in [
        (
            Line::NotSent {
                n: 2,
                why: Unsent::NoTime { secs: 10 },
            },
            "2 due message(s) not sent (too little of the 10 s of a run was left)",
        ),
        (
            Line::NotSent {
                n: 1,
                why: Unsent::After(status(503, "")),
            },
            "1 due message(s) not sent (HTTP 503)",
        ),
        (
            Line::NothingSent(NoSender::KeyUnread("e".into())),
            "nothing was sent: the key could not be read (e)",
        ),
        (
            Line::NothingSent(NoSender::NoLock("e".into())),
            "nothing was sent: the lock was not got (e)",
        ),
        (
            Line::NotListed("e".into()),
            "the messages could not be listed (e)",
        ),
        (
            Line::NotRemoved {
                n: 2,
                e: "e".into(),
            },
            "2 file(s) could not be removed (e)",
        ),
        (
            Line::LostKeyRemoved,
            "the messages of a lost key were removed",
        ),
        (
            Line::FilesUnread(2),
            "2 message file(s) could not be read and were left",
        ),
        (
            unmade(Unmade::NotQueued("e".into())),
            "2 case(s): could not be queued (e)",
        ),
        (
            unmade(Unmade::Withheld),
            "2 case(s): withheld: a file of the case cannot be read",
        ),
        (
            unmade(Unmade::CopyNotRemoved("e".into())),
            "2 case(s): a queued copy beside its .ok could not be removed (e)",
        ),
        (
            unmade(Unmade::OlderNotRemoved("e".into())),
            "2 case(s): an older message of the case could not be removed (e)",
        ),
        (
            Line::RecordsUnread(vec!["a".into(), "b".into()]),
            "the records of a, b could not be read",
        ),
        (
            Line::NoMark("e".into()),
            "no mark for this consultation (e)",
        ),
        (Line::NoSnapshot("e".into()), "no snapshot was made (e)"),
    ] {
        assert_eq!(said(line), format!("arena votes: {words}"));
    }
}

// ------------------------------------------------------------------------------ the GitHub commands

const KEEPS: &str = "the hub keeps a keyed hash of that account's id with this key until c3 arena --forget-github or c3 arena --forget";
const NOBODY: &str =
    "whoever types the code while it is good links their own GitHub account: give it to nobody";
const TURNS: &str =
    "C3 asks every 5 s for up to ten minutes; ending the command does not end the attempt";
const STAY: &str =
    "the votes stay at the hub and count without GitHub; c3 arena --forget deletes them";
const CONFIRM: &str = "c3 arena --confirm-github asks again";
const UNLINK: &str = "c3 arena --forget-github asks again";

/// A line, its words after the topic, its hints.
fn says(line: Line, words: &str, hints: &[&str]) {
    assert_eq!(said(line.clone()), format!("arena votes: {words}"));
    let expected: Vec<String> = hints.iter().map(|h| format!("hint: {h}")).collect();
    assert_eq!(hinted(line), expected, "{words}");
}

// gh-1, one for each reason of R49.
#[test]
fn a_refused_github_command_names_its_reason() {
    let off = "c3 arena --forget deletes the votes and the GitHub link also while telemetry is off";
    let run = NoGithub::Run;
    for (why, words, hints) in [
        (
            NoGithub::Retiring,
            "a deletion of this machine's votes is on its way",
            vec!["c3 arena --forget finishes it"],
        ),
        (
            run(NotAllowed::BuildOff),
            "this build sends no votes",
            vec![],
        ),
        (run(NotAllowed::Child), "this is a child run of C3", vec![]),
        (
            run(NotAllowed::ReviewerWorktree),
            "this run is in a reviewer's worktree",
            vec![],
        ),
        (
            run(NotAllowed::Plugin),
            "this run goes under the plugin's spelling",
            vec![],
        ),
        (run(NotAllowed::TelemetryOff), "telemetry is off", vec![off]),
        (
            run(NotAllowed::NoNotice),
            "the notice that names the votes was not shown here yet",
            vec!["a c3 consult shows the notice"],
        ),
        (
            NoGithub::KeyUnusable("e".into()),
            "the key file cannot be used (e)",
            vec![],
        ),
        (
            NoGithub::OtherIntake {
                key: "I".into(),
                run: "J".into(),
            },
            "the key here is for I, this run for J",
            vec![],
        ),
        (
            NoGithub::OtherIntake {
                key: "I".into(),
                run: String::new(),
            },
            "the key here is for I, this run for none",
            vec![],
        ),
        (
            NoGithub::NotMade("e".into()),
            "no key could be made (e)",
            vec![],
        ),
        (
            NoGithub::NoNonce("e".into()),
            "no nonce could be made (e)",
            vec![],
        ),
    ] {
        let words = format!("refused: {words}; no GitHub request was sent.");
        says(Line::GithubRefused(why), &words, &hints);
    }
}

// gh-2 (R61): four lines, each with the prefix, the code on a line of its own.
#[test]
fn a_code_is_said_with_the_address_or_without_one() {
    let code = |url: Option<&str>| Line::Code {
        name: "n".into(),
        intake: "I".into(),
        heard: status(200, ""),
        code: "ABCD-2345".into(),
        secs: 600,
        url: url.map(str::to_string),
    };
    for (url, lines) in [
        (
            Some("https://hub.example/F/arena"),
            [
                "arena votes: link n at I: HTTP 200, confirmed.",
                "arena votes:   code: ABCD-2345   (good for 600 s)",
                "arena votes:   page: https://hub.example/F/arena",
                "arena votes:   open the page, sign in there with the GitHub account these votes shall count for, and type the code.",
            ],
        ),
        (
            None,
            [
                "arena votes: link n at I: HTTP 200, confirmed.",
                "arena votes:   code: ABCD-2345   (good for 600 s)",
                "arena votes:   page: the hub named no address this C3 prints",
                "arena votes:   on the hub's page, signed in with the GitHub account these votes shall count for, type the code.",
            ],
        ),
    ] {
        let shown = said(code(url));
        println!("{shown}");
        assert_eq!(shown.split('\n').collect::<Vec<_>>(), lines);
        let hints = [KEEPS, NOBODY, TURNS].map(|h| format!("hint: {h}"));
        assert_eq!(hinted(code(url)), hints);
        // said twice, it stands there once and whole
        let mut twice = Said::default();
        twice.say(code(url));
        twice.say(code(url));
        assert_eq!(twice.lines, [shown]);
    }
}

// gh-3 to gh-5, and a `410`.
#[test]
fn the_end_of_a_github_request_in_words() {
    let end = |ask, heard, ended| Line::Github {
        ask,
        name: "n".into(),
        intake: "I".into(),
        heard,
        ended,
    };
    let ends = |ask, code, says, delay| end(ask, status(code, ""), Ended::Says(says, delay));
    for (line, words, hints) in [
        (ends(Ask::LinkStatus, 200, Says::Confirmed, None), "link_status at I: HTTP 200: confirmed - the votes of this key now count for that GitHub account.", vec![]),
        (ends(Ask::LinkStatus, 200, Says::Gone, None), "link_status at I: HTTP 200: gone - the attempt was replaced, unlinked or ran out.", vec![CONFIRM]),
        (ends(Ask::LinkStatus, 403, Says::RefusedForGood, None), "link_status at I: HTTP 403, refused for good.", vec![CONFIRM]),
        (ends(Ask::Link, 409, Says::AlreadyConfirmed, None), "link n at I: HTTP 409, this key is already confirmed.", vec![]),
        (ends(Ask::Link, 404, Says::NotOffered, None), "link n at I: HTTP 404, this intake offers no GitHub confirmation.", vec![CONFIRM]),
        (ends(Ask::Link, 429, Says::TryLater, Some(60)), "link n at I: HTTP 429, try later, in 60 s.", vec![CONFIRM]),
        (ends(Ask::Link, 429, Says::TryLater, None), "link n at I: HTTP 429, try later.", vec![CONFIRM]),
        (ends(Ask::Link, 400, Says::RefusedForGood, None), "link n at I: HTTP 400, refused for good.", vec![CONFIRM]),
        (end(Ask::Link, Heard::Nothing("e".into()), Ended::Says(Says::NotConfirmed, None)), "link n at I: no answer (e), not confirmed.", vec![CONFIRM]),
        (ends(Ask::Unlink, 200, Says::Unlinked, None), "unlink n at I: HTTP 200, confirmed: the hub holds no GitHub link of this key.", vec![STAY]),
        (ends(Ask::Unlink, 429, Says::TryLater, Some(5)), "unlink n at I: HTTP 429, try later, in 5 s.", vec![UNLINK]),
        (ends(Ask::Unlink, 401, Says::RefusedForGood, None), "unlink n at I: HTTP 401, refused for good.", vec![UNLINK]),
        (ends(Ask::Unlink, 500, Says::NotConfirmed, None), "unlink n at I: HTTP 500, not confirmed.", vec![UNLINK]),
        (end(Ask::Unlink, status(410, "retired"), Ended::Signer(Signer::Retired)), "unlink n at I: HTTP 410: retired; the key that signed it was retired here.", vec![]),
        (end(Ask::LinkStatus, status(410, ""), Ended::Signer(Signer::NotHere)), "link_status at I: HTTP 410; the key that signed it was not the one here any more.", vec![]),
        (end(Ask::Link, status(410, ""), Ended::Signer(Signer::NotRetired("e".into()))), "link n at I: HTTP 410; this run could not confirm that the key that signed it is retired (e).", vec![]),
        (Line::NotInTime { asked: 119, last: Some(status(200, "")) }, "not confirmed within ten minutes; 119 question(s) asked, the last: HTTP 200.", vec![CONFIRM]),
        (Line::NotInTime { asked: 0, last: None }, "not confirmed within ten minutes; 0 question(s) asked, the last: none.", vec![CONFIRM]),
    ] {
        says(line, words, &hints);
    }
}

// The words of an answer are its `error`, on one line; an answer without one has none.
#[test]
fn the_words_of_an_answer_are_its_error() {
    for (body, words) in [
        (
            r#"{"ok":false,"error":"bad key\nand more"}"#,
            ": bad key and more",
        ),
        (r#"{"ok":true,"deleted":1}"#, ""),
        (r#"{"error":7}"#, ""),
        ("<html>", ""),
        ("", ""),
    ] {
        let heard = Heard::answer(400, body.as_bytes());
        assert_eq!(heard.to_string(), format!("HTTP 400{words}"), "{body}");
    }
    let long = format!(r#"{{"error":"{}"}}"#, "w".repeat(5000));
    assert!(Heard::answer(400, long.as_bytes()).to_string().len() < 220);
}

// --------------------------------------------------------------------- the hints and the question

const RECORDED: &str =
    "while a deletion record is there C3 queues and sends no events and complaints";
const AGAIN: &str = "c3 forget-me asks again, or finishes what the record says";
const LOCAL: &str = "c3 forget-me --local without --public-ref asks the intake first when C3 has a reference, and removes the local files also when it answers to each that it has no such complaint; without a reference it removes the local files alone";
const REFERENCE: &str = "--public-ref <ref> names a reference";
const ARENA: &str = "c3 arena --forget asks again";
const BACKUPS: &str = "the nightly backups there keep what was deleted for up to 14 days";

#[test]
fn a_line_has_the_hints_of_the_page() {
    let ok = || Some((1, Dropped::Removed));
    let retired = || NoForget::NotRetired("e".into());
    for (line, hints) in [
        (
            refused(Why::Plan(Refusal::NoInstance)),
            vec![LOCAL, REFERENCE],
        ),
        (Line::NoReference, vec![LOCAL, REFERENCE]),
        (asked(status(404, ""), false), vec![LOCAL, REFERENCE]),
        (asked(status(200, ""), true), vec![BACKUPS]),
        (forget(status(200, ""), ok()), vec![BACKUPS]),
        (forget(status(500, ""), None), vec![ARENA]),
        (
            Line::NoForget {
                intake: None,
                why: retired(),
            },
            vec![ARENA],
        ),
        (Line::StillAKey { rounds: 8 }, vec![ARENA]),
        (Line::NoKey, vec![]),
        (Line::AnsweredNo, vec![]),
        (sent(status(503, ""), false, Act::Gone, None), vec![]),
    ] {
        let expected: Vec<String> = hints.iter().map(|h| format!("hint: {h}")).collect();
        assert_eq!(hinted(line), expected);
    }
}

// Each at most once, at the end, and no line twice.
#[test]
fn a_command_says_each_line_and_each_hint_once() {
    let mut s = Said::default();
    s.say(forget(status(200, ""), Some((1, Dropped::Removed))));
    s.record_left();
    s.say(asked(status(503, ""), false));
    s.say(asked(status(503, ""), false));
    s.say(asked(status(200, ""), true));
    s.say(Line::NoReference);
    s.record_left();
    s.end();
    s.end();
    let hints = [RECORDED, AGAIN, LOCAL, REFERENCE, BACKUPS];
    assert_eq!(s.lines.len(), 4 + hints.len(), "{s:?}");
    for (line, hint) in s.lines[4..].iter().zip(hints) {
        assert_eq!(*line, format!("hint: {hint}"));
    }
}

// The clauses of a run are one line; a clause equal to one of the same run is not said again.
#[test]
fn the_clauses_of_a_run_are_one_line() {
    assert_eq!(one_line(&[]), None);
    let line = one_line(&[
        Line::NotListed("e".into()),
        Line::NotListed("e".into()),
        forget(status(200, ""), Some((1, Dropped::Removed))),
        forget(status(500, ""), None),
        sent(status(503, ""), false, Act::Gone, None),
    ]);
    assert_eq!(
        line.unwrap(),
        format!("arena votes: the messages could not be listed (e); forget n at I: HTTP 200, confirmed, 1 case(s) deleted; this run removed the key and its messages here; forget n at I: HTTP 500, not confirmed; n at I: HTTP 503, not confirmed; its file was gone; {ARENA}; {BACKUPS}")
    );
}

// The votes' sentence first, then what is asked and removed of the events and complaints - or nothing more.
#[test]
fn the_question_names_the_votes_first() {
    let votes = "This asks the hub that the arena key here names, if there is a key by then, to delete the votes sent with it, and then - once the hub confirmed it - removes the key and its messages here (what a lost key sent stays at the hub)";
    let files = "the telemetry salt, spool and references";
    let remote = |way_out| Plan::Remote {
        instance: "X".into(),
        references: vec!["T-1".into(), "T-2".into()],
        duty: true,
        way_out,
    };
    let finish = |instance: &str| Plan::Finish {
        instance: instance.into(),
        confirmed: true,
    };
    let local = Plan::LocalOnly {
        instance: "X".into(),
        keep: false,
    };
    let erase = "asks I to erase every event and complaint of instance X (T-1, T-2), and once that is confirmed";
    let plans = [
        (remote(false), format!("{erase} removes {files} under D")),
        (remote(true), format!("{erase} or, as --local asks, once it answers that it has no such complaint removes {files} under D")),
        (finish("X"), format!("finishes the recorded deletion of instance X: it removes {files} of instance X under D and asks the intake nothing")),
        (finish(""), format!("finishes the recorded deletion of this machine's data: it removes {files} of this machine's data under D and asks the intake nothing")),
        (local, format!("removes {files} of instance X under D and asks the intake nothing")),
    ];
    for (plan, then) in plans {
        let ask = |v| question(v, &plan, "I", Path::new("D"));
        assert_eq!(ask(true), format!("{votes}; then it {then}."));
        assert_eq!(ask(false), format!("This {then}."));
    }
    for plan in [Plan::Refused(Refusal::NoInstance), Plan::Nothing] {
        let ask = question(true, &plan, "I", Path::new("D"));
        assert_eq!(ask, format!("{votes}."));
    }
}

// ------------------------------------------------------------------------------ no other sentence

// No file of the client, of the deletion or of their commands makes such a line of its own.
#[test]
fn no_other_sentence_is_printed() {
    let sources = [
        ("votes/client.rs", include_str!("votes/client.rs")),
        ("complaint.rs", include_str!("complaint.rs")),
        ("cli/telemetry.rs", include_str!("../cli/telemetry.rs")),
        ("cli/arena.rs", include_str!("../cli/arena.rs")),
    ];
    for (file, source) in sources {
        for topic in ["codex-telemetry:", "arena votes:", "hint:"] {
            assert!(!source.contains(&format!("\"{topic}")), "{file}: {topic}");
        }
    }
    // the two that act print nothing themselves
    for (file, source) in &sources[..2] {
        assert!(
            !source.contains("print!(") && !source.contains("println!("),
            "{file}"
        );
    }
}
