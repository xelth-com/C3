//! The votes' rules of `.collab/arena/stage2-contract.md` ("C3") against a state in a scratch
//! directory and an injected hub.

use std::cell::RefCell;
use std::path::PathBuf;

use super::plan::{tests::known, Kind};
use super::state::{Outcome, Player, REPLACED};
use super::*;
use crate::telemetry::spool::FLUSH_LOCK;

pub(super) fn temp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "c3-arena-votes-{tag}-{}-{}",
        std::process::id(),
        key::random_hex8()
    ));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn outcome(proven_a: &[u32]) -> Outcome {
    Outcome {
        units: 2,
        players: vec![
            Player {
                m: "a-model".into(),
                proven: proven_a.to_vec(),
                ..Default::default()
            },
            Player {
                m: "b-model".into(),
                proven: vec![2],
                ..Default::default()
            },
        ],
    }
}

fn read(digest: &str, decided: &str, kind: Kind) -> ReadCase {
    ReadCase {
        task: "t".into(),
        digest: digest.into(),
        decided: decided.into(),
        known: known(&["x", "y"], decided),
        folder: known(&[], decided).marks,
        kind,
    }
}

/// The same read of `d1` by a folder that holds the replies `ids`.
fn held(ids: &[&str], decided: &str, kind: Kind) -> ReadCase {
    ReadCase {
        known: known(ids, decided),
        ..read("d1", decided, kind)
    }
}

/// The state with every due time moved into the past.
fn make_due(dir: &Path) {
    let (mut s, _) = state::load(dir, "x").unwrap();
    for c in s.cases.values_mut() {
        for v in c.votes.iter_mut() {
            v.due = "2000-01-01T00:00:00Z".into();
        }
    }
    state::save(dir, &s).unwrap();
}

pub(super) fn answer(status: u16, body: &str) -> Answer {
    Answer {
        status: Some(status),
        body: body.into(),
        ..Default::default()
    }
}

pub(super) fn hub_at(base: &str) -> Hub {
    Hub {
        base: base.into(),
        source: "test".into(),
        error: String::new(),
    }
}

/// A hub that answers from a list, recording every body; the last answer repeats.
struct FakeHub {
    answers: RefCell<Vec<Answer>>,
    bodies: RefCell<Vec<Value>>,
}

impl FakeHub {
    fn new(answers: Vec<Answer>) -> FakeHub {
        FakeHub {
            answers: RefCell::new(answers),
            bodies: RefCell::new(Vec::new()),
        }
    }

    fn post(&self, body: &str, _t: Duration) -> Answer {
        self.bodies
            .borrow_mut()
            .push(serde_json::from_str(body).unwrap());
        let mut a = self.answers.borrow_mut();
        if a.len() > 1 {
            a.remove(0)
        } else {
            a[0].clone()
        }
    }

    /// The payloads posted, as sent.
    fn payloads(&self) -> Vec<String> {
        self.bodies
            .borrow()
            .iter()
            .map(|b| b["payload"].as_str().unwrap().to_string())
            .collect()
    }
}

pub(super) const BASE: &str = "http://127.0.0.1:9/T";

fn now() -> DateTime<Utc> {
    Utc::now()
}

// Nothing is recorded for nothing read; a case with a duel makes one record and no key (the key is
// made at the first vote sent).
#[test]
fn a_plan_records_cases_and_makes_no_key() {
    let d = temp("plan");
    assert!(plan_in(&d, &[], now()).unwrap().steps.is_empty());
    assert!(!state::present(&d));
    let p = plan_in(
        &d,
        &[read(
            "d1",
            "2026-12-16T09:00:00.000Z",
            Kind::Counted(outcome(&[1])),
        )],
        now(),
    )
    .unwrap();
    assert_eq!(p.steps.len(), 1);
    assert!(state::present(&d));
    assert!(!key::key_present(&d));
    let line = status_line(&d, &hub_at(BASE), true, None);
    assert!(line.starts_with("votes: 0 sent, 1 due (from "), "{line}");
    assert!(line.contains(", 0 waiting"), "{line}");
    // before the notice that names the votes was shown, the line says none is sent
    assert!(status_line(&d, &hub_at(BASE), false, None)
        .contains("none is sent before the telemetry notice"));
    let _ = fs::remove_dir_all(&d);
}

// The sender: only due votes, each its own signed request; the hub's answers decide - stored,
// refused (never again), stale (again as the next revision, in the same run), later (stays due,
// the run stops). The key is made at the first vote and the requests verify under it.
#[test]
fn the_sender_follows_the_hubs_answers() {
    let d = temp("send");
    plan_in(
        &d,
        &[
            read(
                "d1",
                "2026-12-16T09:00:00.000Z",
                Kind::Counted(outcome(&[1])),
            ),
            read(
                "d2",
                "2026-12-16T09:00:00.000Z",
                Kind::Counted(outcome(&[])),
            ),
        ],
        now(),
    )
    .unwrap();
    // nothing due yet (due within 24 hours, in the future)
    let hub = FakeHub::new(vec![answer(200, r#"{"ok":true,"state":"stored","rev":1}"#)]);
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &|b, t| hub.post(b, t));
    assert_eq!(r, SendReport::default());
    assert!(hub.bodies.borrow().is_empty());
    assert!(!key::key_present(&d));
    make_due(&d);
    // d1 (due first): stale, the hub holds rev 3; d2: refused; d1 again as rev 4 (due now, so
    // after d2): stored
    let hub = FakeHub::new(vec![
        answer(409, r#"{"ok":false,"error":"stale","rev":3}"#),
        answer(400, r#"{"ok":false,"error":"players: 2..=32"}"#),
        answer(200, r#"{"ok":true,"state":"stored","rev":4}"#),
    ]);
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &|b, t| hub.post(b, t));
    assert_eq!((r.sent, r.refused, r.stale), (1, 1, 1), "{r:?}");
    let k = match key::read_key(&d) {
        key::KeyState::Key(k) => k,
        other => panic!("{other:?}"),
    };
    for b in hub.bodies.borrow().iter() {
        assert_eq!(b["key"].as_str().unwrap(), k.public_hex());
        assert_eq!(
            b["sig"].as_str().unwrap(),
            k.sign_hex(b["payload"].as_str().unwrap())
        );
    }
    let s = state::peek(&d).unwrap().unwrap();
    let c1 = &s.cases["d1"];
    assert_eq!(
        c1.votes
            .iter()
            .map(|v| (v.rev, v.state.as_str()))
            .collect::<Vec<_>>(),
        [(1, STALE), (4, SENT)]
    );
    assert_eq!(c1.votes[1].answer, "stored");
    assert_eq!(hub.payloads().len(), 3);
    let sent: state::CasePayload = serde_json::from_str(&hub.payloads()[2]).unwrap();
    assert_eq!((sent.case.as_str(), sent.rev), (c1.case.as_str(), 4));
    let c2 = &s.cases["d2"];
    assert_eq!(c2.votes[0].state, REFUSED);
    assert_eq!(c2.votes[0].answer, "HTTP 400: players: 2..=32");
    // nothing is sent again: refused stays refused, sent stays sent
    let hub = FakeHub::new(vec![answer(200, r#"{"ok":true,"state":"stored","rev":1}"#)]);
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &|b, t| hub.post(b, t));
    assert_eq!(r, SendReport::default());
    // a new revision, the hub busy: it stays due with its attempt counted, the run stops, and a
    // later change goes under the next number (the tried one may have reached the hub)
    plan_in(
        &d,
        &[read(
            "d1",
            "2026-12-17T09:00:00.000Z",
            Kind::Counted(outcome(&[])),
        )],
        now(),
    )
    .unwrap();
    make_due(&d);
    let hub = FakeHub::new(vec![answer(503, "")]);
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &|b, t| hub.post(b, t));
    assert_eq!(r.stopped, "HTTP 503");
    assert_eq!(hub.bodies.borrow().len(), 1);
    let s = state::peek(&d).unwrap().unwrap();
    let last = s.cases["d1"].votes.last().unwrap().clone();
    assert_eq!((last.rev, last.state.as_str(), last.attempts), (5, DUE, 1));
    plan_in(
        &d,
        &[read(
            "d1",
            "2026-12-17T10:00:00.000Z",
            Kind::Counted(outcome(&[1])),
        )],
        now(),
    )
    .unwrap();
    let s = state::peek(&d).unwrap().unwrap();
    let revs: Vec<(u64, &str)> = s.cases["d1"]
        .votes
        .iter()
        .map(|v| (v.rev, v.state.as_str()))
        .collect();
    assert_eq!(revs, [(1, STALE), (4, SENT), (5, REPLACED), (6, DUE)]);
    let _ = fs::remove_dir_all(&d);
}

// The sender waits for nothing: another sender of votes, a deletion under way, a
// deletion of the votes not confirmed - nothing is sent.
#[test]
fn nothing_is_sent_while_a_deletion_is_under_way() {
    let d = temp("blocked");
    plan_in(
        &d,
        &[read(
            "d1",
            "2026-12-16T09:00:00.000Z",
            Kind::Counted(outcome(&[1])),
        )],
        now(),
    )
    .unwrap();
    make_due(&d);
    let hub = FakeHub::new(vec![answer(200, r#"{"ok":true,"state":"stored","rev":1}"#)]);
    {
        let _held = lock_within(&d.join(SEND_LOCK), Duration::ZERO)
            .unwrap()
            .unwrap();
        let r = send_due_in(&d, BASE, Duration::from_secs(30), &|b, t| hub.post(b, t));
        assert_eq!(r.skipped, "votes are being sent already");
    }
    fs::write(d.join("forget-pending.json"), "{}").unwrap();
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &|b, t| hub.post(b, t));
    assert!(r.skipped.contains("deletion"), "{r:?}");
    assert!(plan_in(&d, &[], now()).is_err());
    fs::remove_file(d.join("forget-pending.json")).unwrap();
    assert!(hub.bodies.borrow().is_empty());
    let _ = fs::remove_dir_all(&d);
}

// forget: the signed `forget` first; the key and the records go only after the hub confirmed; a
// deletion not confirmed keeps both, says so, holds every vote back and can be repeated.
#[test]
fn forget_deletes_the_key_only_after_the_hub_confirmed() {
    let d = temp("forget");
    // nothing at all: nothing
    let hub = FakeHub::new(vec![answer(200, r#"{"ok":true,"deleted":{"cases":0}}"#)]);
    assert_eq!(
        forget_in(&d, &hub_at(BASE), &|b, t| hub.post(b, t)),
        ForgetVotes::Nothing
    );
    // records but no key: nothing was ever sent - the records go, nothing is asked
    plan_in(
        &d,
        &[read(
            "d1",
            "2026-12-16T09:00:00.000Z",
            Kind::Counted(outcome(&[1])),
        )],
        now(),
    )
    .unwrap();
    assert!(matches!(
        forget_in(&d, &hub_at(BASE), &|b, t| hub.post(b, t)),
        ForgetVotes::Deleted(_)
    ));
    assert!(hub.bodies.borrow().is_empty());
    let s = state::peek(&d).unwrap().unwrap();
    assert!(s.cases.is_empty() && !s.floor.is_empty());
    // what was decided before the deletion is not voted again
    plan_in(
        &d,
        &[read(
            "d1",
            "2026-12-16T09:00:00.000Z",
            Kind::Counted(outcome(&[1])),
        )],
        now(),
    )
    .unwrap();
    assert!(state::peek(&d).unwrap().unwrap().cases.is_empty());
    // a key: the hub does not confirm - kept, marked, nothing planned or sent
    fs::remove_file(state::state_path(&d)).unwrap();
    plan_in(
        &d,
        &[read(
            "d1",
            "2026-12-16T09:00:00.000Z",
            Kind::Counted(outcome(&[1])),
        )],
        now(),
    )
    .unwrap();
    make_due(&d);
    let ok = FakeHub::new(vec![answer(200, r#"{"ok":true,"state":"stored","rev":1}"#)]);
    send_due_in(&d, BASE, Duration::from_secs(30), &|b, t| ok.post(b, t));
    assert!(key::key_present(&d));
    let busy = FakeHub::new(vec![answer(502, r#"{"ok":false,"error":"database"}"#)]);
    assert_eq!(
        forget_in(&d, &hub_at(BASE), &|b, t| busy.post(b, t)),
        ForgetVotes::NotDeleted("HTTP 502: database".into())
    );
    assert_eq!(busy.payloads(), [FORGET_PAYLOAD]);
    assert!(key::key_present(&d));
    let s = state::peek(&d).unwrap().unwrap();
    let mark = s.forget.clone().unwrap();
    assert_eq!(
        (mark.attempts, mark.last_error.as_str()),
        (1, "HTTP 502: database")
    );
    assert_eq!(s.cases.len(), 1);
    assert!(plan_in(&d, &[], now()).is_err());
    assert!(
        status_line(&d, &hub_at(BASE), true, None).contains("a deletion of the votes is pending")
    );
    // repeated, confirmed: the key goes, then the records
    let done = FakeHub::new(vec![answer(200, r#"{"ok":true,"deleted":{"cases":1}}"#)]);
    let r = forget_in(&d, &hub_at(BASE), &|b, t| done.post(b, t));
    assert!(
        matches!(&r, ForgetVotes::Deleted(l) if l.contains("1 case(s)")),
        "{r:?}"
    );
    assert!(!key::key_present(&d));
    let s = state::peek(&d).unwrap().unwrap();
    assert!(s.forget.is_none() && s.cases.is_empty() && !s.floor.is_empty());
    // the hub's refused address: nothing asked, nothing deleted
    keyed(&d, BASE);
    let refused = Hub {
        error: "the intake URL 'x' is not an absolute URL".into(),
        ..hub_at("")
    };
    assert!(matches!(
        forget_in(&d, &refused, &|b, t| done.post(b, t)),
        ForgetVotes::NotDeleted(_)
    ));
    assert!(key::key_present(&d));
    let _ = fs::remove_dir_all(&d);
}

// The notice: a first run shows the whole notice, which names the votes; whoever saw the old one
// (marker `1`) sees the short paragraph once; no vote is sent before the marker says 2.
#[test]
fn the_notice_names_the_votes_once() {
    let d = temp("notice");
    let shown = || {
        let mut out = Vec::new();
        crate::telemetry::show_first_run_notice_in(&d, &mut out);
        String::from_utf8(out).unwrap()
    };
    assert!(!crate::telemetry::votes_notice_shown_in(&d));
    let first = shown();
    assert!(first.contains("arena votes"), "{first}");
    assert_eq!(fs::read_to_string(d.join("notice-shown")).unwrap(), "2");
    assert!(crate::telemetry::votes_notice_shown_in(&d));
    assert_eq!(shown(), "");
    fs::write(d.join("notice-shown"), "1").unwrap();
    assert!(!crate::telemetry::votes_notice_shown_in(&d));
    let again = shown();
    assert!(
        again.starts_with("C3 telemetry now also sends arena votes"),
        "{again}"
    );
    assert!(again.lines().count() <= 3);
    assert!(crate::telemetry::votes_notice_shown_in(&d));
    assert_eq!(shown(), "");
    let _ = fs::remove_dir_all(&d);
}

// (F02-9) A notice that could not be printed was not shown: the marker stays, the votes wait, and the
// next run shows it.
#[test]
fn a_notice_that_did_not_go_out_was_not_shown() {
    struct Broken(bool);
    impl std::io::Write for Broken {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            match self.0 {
                true => Err(std::io::ErrorKind::BrokenPipe.into()),
                false => Ok(b.len()),
            }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
    }
    let d = temp("unshown");
    for before in [None, Some("1")] {
        if let Some(b) = before {
            fs::write(d.join("notice-shown"), b).unwrap();
        }
        for at_write in [true, false] {
            crate::telemetry::show_first_run_notice_in(&d, &mut Broken(at_write));
            assert!(!crate::telemetry::votes_notice_shown_in(&d));
            assert_eq!(
                fs::read_to_string(d.join("notice-shown")).ok().as_deref(),
                before
            );
        }
    }
    let _ = fs::remove_dir_all(&d);
}

// The telemetry status names both files; the key's content never appears.
#[test]
fn the_status_names_the_files_and_never_the_key() {
    let d = temp("status");
    let lines = status_lines(&d, &hub_at(BASE)).join("\n");
    assert!(lines.contains("arena key  : none yet"), "{lines}");
    assert!(lines.contains("arena votes: none yet"), "{lines}");
    let k = keyed(&d, BASE);
    plan_in(
        &d,
        &[read(
            "d1",
            "2026-12-16T09:00:00.000Z",
            Kind::Waits("why".into()),
        )],
        now(),
    )
    .unwrap();
    let seed = fs::read_to_string(key::key_path(&d)).unwrap();
    let lines = status_lines(&d, &hub_at(BASE)).join("\n");
    assert!(lines.contains(&k.voter()), "{lines}");
    assert!(lines.contains("1 waiting (why)"), "{lines}");
    assert!(!lines.contains(seed.trim()), "{lines}");
    let _ = fs::remove_dir_all(&d);
}

// `--confirm-github`: `link` with a fresh nonce, the address and the code said, `link_status`
// until confirmed; a code no longer pending, a hub without accounts (404): not confirmed. The key
// is made for it; all three messages are signed with it.
#[test]
fn a_github_confirmation_waits_for_the_hub() {
    let d = temp("link");
    let link = answer(
        200,
        r#"{"ok":true,"code":"ABCD-2345","url":"https://xelth.com/C3/ARENA/confirm","expires_in":600}"#,
    );
    let hub = FakeHub::new(vec![
        link.clone(),
        answer(200, r#"{"ok":true,"confirmed":false,"pending":true}"#),
        answer(503, ""),
        answer(200, r#"{"ok":true,"confirmed":true,"pending":false}"#),
    ]);
    let mut lines = Vec::new();
    let code = link_and_wait(
        &d,
        BASE,
        &|b, t| hub.post(b, t),
        Duration::from_millis(5),
        &mut |l| lines.push(l),
    );
    assert_eq!(code, 0, "{lines:?}");
    assert!(
        lines[0].contains("open https://xelth.com/C3/ARENA/confirm"),
        "{lines:?}"
    );
    assert!(lines[0].contains("ABCD-2345"), "{lines:?}");
    assert!(lines.last().unwrap().contains("confirmed"), "{lines:?}");
    let p = hub.payloads();
    assert_eq!(p.len(), 4);
    let first: Value = serde_json::from_str(&p[0]).unwrap();
    assert_eq!(first["kind"], "link");
    let nonce = first["nonce"].as_str().unwrap();
    assert!(nonce.len() == 16 && nonce.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(p[1], r#"{"v":1,"kind":"link_status"}"#);
    assert!(key::key_present(&d));
    // no longer pending: not confirmed
    let hub = FakeHub::new(vec![
        link,
        answer(200, r#"{"ok":true,"confirmed":false,"pending":false}"#),
    ]);
    let mut lines = Vec::new();
    let code = link_and_wait(
        &d,
        BASE,
        &|b, t| hub.post(b, t),
        Duration::from_millis(5),
        &mut |l| lines.push(l),
    );
    assert_eq!(code, 1);
    assert!(
        lines.last().unwrap().contains("no longer pending"),
        "{lines:?}"
    );
    // a hub without GitHub accounts
    let hub = FakeHub::new(vec![answer(404, r#"{"ok":false,"error":"not found"}"#)]);
    let mut lines = Vec::new();
    let code = link_and_wait(
        &d,
        BASE,
        &|b, t| hub.post(b, t),
        Duration::from_millis(5),
        &mut |l| lines.push(l),
    );
    assert_eq!(code, 1);
    assert!(
        lines[0].contains("offers no GitHub confirmation"),
        "{lines:?}"
    );
    let _ = fs::remove_dir_all(&d);
}

/// A loopback hub answering every request with `status` and `body`; the bodies come back.
fn loopback_hub(status: u16, body: &'static str) -> (String, std::sync::mpsc::Receiver<String>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut len = 0usize;
            let mut line = String::new();
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap_or(0);
                }
            }
            let mut buf = vec![0u8; len];
            let _ = reader.read_exact(&mut buf);
            let _ = tx.send(String::from_utf8_lossy(&buf).to_string());
            let _ = stream.write_all(
                format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            );
        }
    });
    (format!("http://{addr}/T"), rx)
}

// `c3 forget-me --local` (no public reference): the votes are asked first; a hub that does not
// confirm keeps the key and the records (said, exit 3) while the rest goes; one that confirms takes
// the key with it.
#[test]
fn forget_local_keeps_the_key_unless_the_hub_confirmed() {
    let req = crate::telemetry::ForgetRequest {
        public_ref: None,
        local: true,
        yes: true,
    };
    let d = temp("local");
    keyed(&d, BASE);
    plan_in(
        &d,
        &[read(
            "d1",
            "2026-12-16T09:00:00.000Z",
            Kind::Counted(outcome(&[1])),
        )],
        now(),
    )
    .unwrap();
    fs::write(d.join("salt"), "s").unwrap();
    let (base, bodies) = loopback_hub(503, "");
    rehome(&d, &base);
    let out = crate::telemetry::forget_at(&hub_at(&base), &d, &req, |_| true);
    let text = out.lines.join("\n");
    assert_eq!(out.exit, 3, "{text}");
    assert!(
        text.contains("no vote is sent and the arena key stays"),
        "{text}"
    );
    let sent: Value = serde_json::from_str(&bodies.try_recv().unwrap()).unwrap();
    assert_eq!(sent["payload"], FORGET_PAYLOAD);
    assert!(key::key_present(&d));
    assert!(state::peek(&d).unwrap().unwrap().forget.is_some());
    assert!(!d.join("salt").exists());
    let (base, _bodies) = loopback_hub(200, r#"{"ok":true,"deleted":{"cases":0}}"#);
    rehome(&d, &base);
    let out = crate::telemetry::forget_at(&hub_at(&base), &d, &req, |_| true);
    let text = out.lines.join("\n");
    assert_eq!(out.exit, 0, "{text}");
    assert!(
        text.contains("the hub deleted this installation's arena votes"),
        "{text}"
    );
    assert!(!key::key_present(&d));
    let _ = fs::remove_dir_all(&d);
}

// No vote goes before the notice's marker says 2 (the marker directory injected); a vote due now
// is what starts the detached sender, one due later is not.
#[test]
fn no_vote_before_the_notice_names_them() {
    let d = temp("marker");
    let home = temp("marker-home");
    plan_in(
        &d,
        &[read(
            "d1",
            "2026-12-16T09:00:00.000Z",
            Kind::Counted(outcome(&[1])),
        )],
        now(),
    )
    .unwrap();
    // due later: the sender is not started for it
    assert!(!sender_due(&d, &hub_at(BASE), true, now()));
    make_due(&d);
    assert!(sender_due(&d, &hub_at(BASE), true, now()));
    assert!(!sender_due(&d, &hub_at(BASE), false, now()));
    let hub = FakeHub::new(vec![answer(200, r#"{"ok":true,"state":"stored","rev":1}"#)]);
    // no marker, then the old marker `1`: nothing is sent
    for marker in [None, Some("1")] {
        if let Some(m) = marker {
            fs::write(home.join("notice-shown"), m).unwrap();
        }
        let r = send_due_with(
            &d,
            &home,
            &hub_at(BASE),
            Duration::from_secs(30),
            &|b, t| hub.post(b, t),
        );
        assert!(r.skipped.contains("notice"), "{r:?}");
        assert!(hub.bodies.borrow().is_empty());
        assert!(!key::key_present(&d));
    }
    // a refused intake URL: nothing
    fs::write(home.join("notice-shown"), "2").unwrap();
    let refused = Hub {
        error: "the intake URL 'x' is not an absolute URL".into(),
        ..hub_at("")
    };
    let r = send_due_with(&d, &home, &refused, Duration::from_secs(30), &|b, t| {
        hub.post(b, t)
    });
    assert!(r.skipped.contains("not sent"), "{r:?}");
    // the marker says 2: sent
    let r = send_due_with(
        &d,
        &home,
        &hub_at(BASE),
        Duration::from_secs(30),
        &|b, t| hub.post(b, t),
    );
    assert_eq!(r.sent, 1, "{r:?}");
    assert!(!sender_due(&d, &hub_at(BASE), true, now()));
    let _ = fs::remove_dir_all(&d);
    let _ = fs::remove_dir_all(&home);
}

// `--forget-github` against a loopback hub: no key, nothing to take back; the signed `unlink`; a
// hub that does not answer it, or no hub: said, not done.
#[test]
fn forget_github_sends_a_signed_unlink() {
    let d = temp("unlink");
    let mut lines = Vec::new();
    assert_eq!(unlink_in(&d, Ok(BASE.into()), &mut |l| lines.push(l)), 0);
    assert!(lines[0].contains("there is no arena key"), "{lines:?}");
    let (base, bodies) = loopback_hub(200, r#"{"ok":true}"#);
    let k = keyed(&d, &base);
    let mut lines = Vec::new();
    assert_eq!(unlink_in(&d, Ok(base), &mut |l| lines.push(l)), 0);
    assert!(
        lines[0].contains("took the GitHub confirmation"),
        "{lines:?}"
    );
    let sent: Value = serde_json::from_str(&bodies.try_recv().unwrap()).unwrap();
    assert_eq!(sent["payload"], r#"{"v":1,"kind":"unlink"}"#);
    assert_eq!(sent["key"].as_str().unwrap(), k.public_hex());
    assert_eq!(
        sent["sig"].as_str().unwrap(),
        k.sign_hex(r#"{"v":1,"kind":"unlink"}"#)
    );
    // another hub than the key's gets nothing
    let mut lines = Vec::new();
    assert_eq!(unlink_in(&d, Ok(BASE.into()), &mut |l| lines.push(l)), 1);
    assert!(lines[0].contains("one key votes at one hub"), "{lines:?}");
    let (base, _bodies) = loopback_hub(503, r#"{"ok":false,"error":"database"}"#);
    rehome(&d, &base);
    let mut lines = Vec::new();
    assert_eq!(unlink_in(&d, Ok(base), &mut |l| lines.push(l)), 3);
    assert!(lines[0].contains("HTTP 503: database"), "{lines:?}");
    let mut lines = Vec::new();
    assert_eq!(
        unlink_in(&d, Err("no hub".into()), &mut |l| lines.push(l)),
        1
    );
    let _ = fs::remove_dir_all(&d);
}

fn plan_one(d: &Path, decided: &str, kind: Kind) {
    plan_in(d, &[read("d1", decided, kind)], now()).unwrap();
}

const STORED: &str = r#"{"ok":true,"state":"stored","rev":1}"#;

// (F20-1) A case that begins to wait sends nothing, also not the revision that was due before;
// an older state of it does not end the wait; once it counts again the newer outcome goes.
#[test]
fn a_case_that_waits_holds_its_due_revision_back() {
    let d = temp("held");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    plan_one(&d, "2026-12-16T10:00:00.000Z", Kind::Waits("why".into()));
    let send = |hub: &FakeHub| {
        send_due_in(&d, BASE, Duration::from_secs(30), &|b, t| hub.post(b, t));
        hub.payloads()
    };
    assert!(send(&FakeHub::new(vec![answer(200, STORED)])).is_empty());
    assert!(!sender_due(&d, &hub_at(BASE), true, now()));
    let line = status_line(&d, &hub_at(BASE), true, None);
    assert!(line.contains("0 sent, 0 due, 1 waiting"), "{line}");
    // another worktree still has the records of 09:00
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    assert!(send(&FakeHub::new(vec![answer(200, STORED)])).is_empty());
    // the name may be told now
    plan_one(
        &d,
        "2026-12-16T10:00:00.000Z",
        Kind::Counted(outcome(&[1, 2])),
    );
    let went = send(&FakeHub::new(vec![answer(200, STORED)]));
    assert_eq!(went.len(), 1);
    assert!(
        went[0].contains(r#""rev":1"#) && went[0].contains(r#""proven":[1,2]"#),
        "{}",
        went[0]
    );
    // an old state of a case that was voted does not make it wait
    plan_one(&d, "2026-12-16T09:30:00.000Z", Kind::Waits("why".into()));
    assert!(state::peek(&d).unwrap().unwrap().waiting.is_empty());
    let _ = fs::remove_dir_all(&d);
}

// (F20-2) Votes were sent and the key is gone: nobody can delete them at the hub, and that is what
// is said; the records with the case ids are set aside, the next deletion has nothing left to do.
#[test]
fn a_lost_key_is_said_and_never_a_deletion() {
    let d = temp("lost");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    let hub = FakeHub::new(vec![answer(200, STORED)]);
    send_due_in(&d, BASE, Duration::from_secs(30), &|b, t| hub.post(b, t));
    let case = state::peek(&d).unwrap().unwrap().cases["d1"].case.clone();
    fs::remove_file(key::key_path(&d)).unwrap();
    assert!(to_forget(&d));
    let silent = FakeHub::new(vec![]);
    let r = forget_in(&d, &hub_at(BASE), &|b, t| silent.post(b, t));
    let ForgetVotes::KeyLost(said) = &r else {
        panic!("{r:?}")
    };
    assert!(said.contains("1 case stays at the hub"), "{said}");
    assert!(silent.bodies.borrow().is_empty());
    let aside: Vec<_> = fs::read_dir(&d)
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("arena-votes.left-at-hub-")
        })
        .collect();
    assert_eq!(aside.len(), 1);
    assert!(fs::read_to_string(aside[0].path()).unwrap().contains(&case));
    let s = state::peek(&d).unwrap().unwrap();
    assert!(s.cases.is_empty() && s.forget.is_none() && !s.floor.is_empty());
    assert!(!to_forget(&d));
    let _ = fs::remove_dir_all(&d);
}

// (F20-4) A decision made in the same second as a deletion, before it, is not voted again.
#[test]
fn the_second_of_a_deletion_is_forgotten_too() {
    let d = temp("floor");
    let decided = Utc::now();
    let text = decided.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    keyed(&d, BASE);
    let done = FakeHub::new(vec![answer(200, r#"{"ok":true,"deleted":{"cases":0}}"#)]);
    let r = forget_in(&d, &hub_at(BASE), &|b, t| done.post(b, t));
    assert!(matches!(r, ForgetVotes::Deleted(_)), "{r:?}");
    plan_one(&d, &text, Kind::Counted(outcome(&[1])));
    assert!(state::peek(&d).unwrap().unwrap().cases.is_empty());
    // what is decided later is
    let later = (decided + chrono::Duration::minutes(1)).to_rfc3339();
    plan_one(&d, &later, Kind::Counted(outcome(&[1])));
    assert_eq!(state::peek(&d).unwrap().unwrap().cases.len(), 1);
    let _ = fs::remove_dir_all(&d);
}

// (F20-5; K1) While the hub is asked to forget - the deletion holds both locks to its end - another
// command is refused at once by the request, not held up by the state's lock.
#[test]
fn asking_the_hub_to_forget_refuses_a_plan_at_once() {
    let d = temp("nolock");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    keyed(&d, BASE);
    let r = forget_in(&d, &hub_at(BASE), &|_, _| {
        assert!(state::lock(&d, Duration::ZERO).is_err());
        let t0 = Instant::now();
        let e = plan_in(&d, &[], now()).unwrap_err();
        // (F15-1) the request recorded before the mark refuses it first
        assert!(e.contains("arena votes was asked for"), "{e}");
        assert!(
            t0.elapsed() < Duration::from_millis(500),
            "{:?}",
            t0.elapsed()
        );
        answer(200, r#"{"ok":true,"deleted":{"cases":1}}"#)
    });
    assert!(matches!(r, ForgetVotes::Deleted(_)), "{r:?}");
    let _ = fs::remove_dir_all(&d);
}

// (F20-3) A findings file that is missing or does not read is no reason to take a vote back; a
// withdrawal that came from incomplete records goes when the same decision counts again.
#[test]
fn records_that_are_not_all_there_take_no_vote_back() {
    let d = temp("records");
    let task = d.join("collab").join("t");
    fs::create_dir_all(&task).unwrap();
    let ledger = r#"{"codex":{"consults":[{"n":1,"when":"2026-12-16T09:00:00.000Z"}]}}"#;
    fs::write(task.join("sessions.json"), ledger).unwrap();
    let tasks = || {
        let mut notes = Vec::new();
        let t = crate::arena::read_tasks(&d.join("collab"), "", &mut notes).unwrap();
        (t, notes.join("; "))
    };
    // missing: read for the table, not for the votes
    let (t, notes) = tasks();
    assert!(t.len() == 1 && !t[0].findings_file && notes.is_empty());
    assert!(read::read_task(&t[0]).is_empty());
    // half written: the task is left out and said
    fs::write(task.join("findings.json"), r#"{"findings":["#).unwrap();
    let (t, notes) = tasks();
    assert!(t.is_empty() && notes.contains("does not parse"), "{notes}");
    // a folder in its place: cannot be read, the same
    fs::remove_file(task.join("findings.json")).unwrap();
    fs::create_dir(task.join("findings.json")).unwrap();
    let (t, notes) = tasks();
    assert!(t.is_empty() && notes.contains("cannot be read"), "{notes}");

    // records that know less change nothing; what equally full ones say now is the case
    let v = temp("back");
    plan_one(&v, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&v);
    let hub = FakeHub::new(vec![answer(200, STORED)]);
    send_due_in(&v, BASE, Duration::from_secs(30), &|b, t| hub.post(b, t));
    plan_one(&v, "2026-12-16T10:00:00.000Z", Kind::NotCounted);
    let outcome_now = || {
        state::peek(&v).unwrap().unwrap().cases["d1"]
            .outcome
            .clone()
    };
    assert!(outcome_now().is_withdrawal());
    plan_one(&v, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    assert!(outcome_now().is_withdrawal());
    plan_one(&v, "2026-12-16T10:00:00.000Z", Kind::Counted(outcome(&[1])));
    assert_eq!(outcome_now(), outcome(&[1]));
    plan_one(&v, "2026-12-16T10:00:00.000Z", Kind::NotCounted);
    assert!(outcome_now().is_withdrawal());
    let _ = fs::remove_dir_all(&d);
    let _ = fs::remove_dir_all(&v);
}

// (F23-1) A second worktree with its own records holds one reply of a case the first one voted on:
// what is missing there takes nothing back and holds nothing up.
#[test]
fn a_part_of_a_case_changes_nothing() {
    let d = temp("part");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    let before = state::peek(&d).unwrap().unwrap();
    for kind in [
        Kind::NotCounted,
        Kind::Waits("why".into()),
        Kind::Counted(outcome(&[2])),
    ] {
        let mut part = read("d1", "2026-12-16T12:00:00.000Z", kind);
        part.known.replies.remove("y");
        plan_in(&d, &[part], now()).unwrap();
        assert_eq!(state::peek(&d).unwrap().unwrap(), before);
    }
    // the whole case with one reply more is read as ever
    let mut more = read("d1", "2026-12-16T13:00:00.000Z", Kind::NotCounted);
    more.known.replies.insert("z".into());
    plan_in(&d, &[more], now()).unwrap();
    let c = &state::peek(&d).unwrap().unwrap().cases["d1"];
    assert!(c.outcome.is_withdrawal() && c.known.replies.len() == 3);
    let _ = fs::remove_dir_all(&d);
}

// (F25-1) A read that changes nothing leaves no trace: an older one with more replies does not shut
// out the folder that voted, and does not end a wait.
#[test]
fn a_read_that_is_not_taken_leaves_no_trace() {
    let d = temp("trace");
    let plan = |r: ReadCase| plan_in(&d, &[r], now()).unwrap().steps;
    let (two, three) = (&["x", "y"], &["x", "y", "z"]);
    plan(held(
        two,
        "2026-12-16T10:00:00Z",
        Kind::Counted(outcome(&[1])),
    ));
    let before = state::peek(&d).unwrap().unwrap();
    plan(held(
        three,
        "2026-12-16T09:00:00Z",
        Kind::Counted(outcome(&[2])),
    ));
    assert_eq!(state::peek(&d).unwrap().unwrap(), before);
    // the folder that voted decides again
    let steps = plan(held(
        two,
        "2026-12-16T11:00:00Z",
        Kind::Counted(outcome(&[])),
    ));
    assert_eq!(steps.len(), 1, "{steps:?}");
    // the case waits; an older read that counts nothing does not let the due revision go out
    plan(held(two, "2026-12-16T12:00:00Z", Kind::Waits("why".into())));
    plan(held(three, "2026-12-16T09:00:00Z", Kind::NotCounted));
    let s = state::peek(&d).unwrap().unwrap();
    assert!(s.waiting.contains_key("d1") && state::due_votes(&s).count() == 0);
    let _ = fs::remove_dir_all(&d);
}

// (F25-1) Two folders that each hold a reply the other lacks: the one that voted leads until a
// folder holds all of them; that one is taken also with the same newest decision.
#[test]
fn a_folder_with_other_replies_is_not_the_whole_case() {
    let d = temp("other");
    let plan = |r: ReadCase| plan_in(&d, &[r], now()).unwrap().steps;
    plan(held(
        &["x", "y"],
        "2026-12-16T10:00:00Z",
        Kind::Counted(outcome(&[1])),
    ));
    let steps = plan(held(
        &["x", "z"],
        "2026-12-16T11:00:00Z",
        Kind::Counted(outcome(&[])),
    ));
    assert!(steps.is_empty(), "{steps:?}");
    let all = held(
        &["x", "y", "z"],
        "2026-12-16T10:00:00Z",
        Kind::Counted(outcome(&[])),
    );
    assert_eq!(plan(all).len(), 1);
    let _ = fs::remove_dir_all(&d);
}

// (F25-2) Deleted twice, or deleted while it only waited: a case whose decision is ahead of the
// clock stays out up to the newest time it had.
#[test]
fn a_forgotten_case_keeps_its_newest_time() {
    let d = temp("twice");
    let at = |h: i64| (Utc::now() + chrono::Duration::hours(h)).to_rfc3339();
    let cases = || state::peek(&d).unwrap().unwrap().cases.len();
    let forget = || {
        keyed(&d, BASE);
        let done = FakeHub::new(vec![answer(200, r#"{"ok":true,"deleted":{"cases":0}}"#)]);
        let r = forget_in(&d, &hub_at(BASE), &|b, t| done.post(b, t));
        assert!(matches!(r, ForgetVotes::Deleted(_)), "{r:?}");
    };
    let later = at(49);
    plan_one(&d, &at(48), Kind::Counted(outcome(&[1])));
    forget();
    plan_one(&d, &later, Kind::Counted(outcome(&[1])));
    assert_eq!(cases(), 1);
    forget();
    plan_one(&d, &later, Kind::Counted(outcome(&[1])));
    assert_eq!(cases(), 0);
    // a case that only waited
    let waited = at(60);
    plan_one(&d, &waited, Kind::Waits("why".into()));
    assert!(to_forget(&d));
    forget();
    plan_one(&d, &waited, Kind::Counted(outcome(&[1])));
    assert_eq!(cases(), 0);
    let _ = fs::remove_dir_all(&d);
}

// (F23-3) A forgotten case that bears a time ahead of the clock is not voted again, and it does not
// keep out what is decided after the deletion.
#[test]
fn a_decision_ahead_of_the_clock_does_not_move_the_floor() {
    let d = temp("ahead");
    let at = |m: i64| (Utc::now() + chrono::Duration::minutes(m)).to_rfc3339();
    let ahead = at(24 * 60);
    plan_one(&d, &ahead, Kind::Counted(outcome(&[1])));
    keyed(&d, BASE);
    let done = FakeHub::new(vec![answer(200, r#"{"ok":true,"deleted":{"cases":0}}"#)]);
    let r = forget_in(&d, &hub_at(BASE), &|b, t| done.post(b, t));
    assert!(matches!(r, ForgetVotes::Deleted(_)), "{r:?}");
    plan_one(&d, &ahead, Kind::Counted(outcome(&[1])));
    assert!(state::peek(&d).unwrap().unwrap().cases.is_empty());
    let new = read("d2", &at(5), Kind::Counted(outcome(&[1])));
    plan_in(&d, &[new], now()).unwrap();
    let s = state::peek(&d).unwrap().unwrap();
    assert!(s.cases.len() == 1 && s.cases.contains_key("d2"));
    let _ = fs::remove_dir_all(&d);
}

// (F23-4) The hub had fewer cases than it took (an earlier deletion whose answer was lost): the votes
// are at this hub alone, so the deletion is done, and the difference is said.
#[test]
fn a_hub_with_fewer_cases_than_sent_ends_the_deletion_and_is_said() {
    let d = sent_home("fewer", BASE);
    let hub = FakeHub::new(vec![answer(200, r#"{"ok":true,"deleted":{"cases":0}}"#)]);
    let r = forget_in(&d, &hub_at(BASE), &|b, t| hub.post(b, t));
    assert!(
        matches!(&r, ForgetVotes::Deleted(l) if l.contains("showed 1 as sent")),
        "{r:?}"
    );
    assert!(!key::key_present(&d) && !to_forget(&d));
    let _ = fs::remove_dir_all(&d);
}

// (F23-5) A state that does not read is replaced by one with a floor in the same step: after any
// read of it, old cases are not voted anew.
#[test]
fn an_unreadable_state_leaves_a_floor_on_disk() {
    let d = temp("floor-first");
    fs::write(state::state_path(&d), "{").unwrap();
    let _ = state::load(&d, "2026-12-17T10:00:00.000Z").unwrap();
    let s = state::peek(&d).unwrap().unwrap();
    assert_eq!(s.floor, "2026-12-17T10:00:00.000Z");
    assert_eq!(state::aside_files(&d, state::UNREAD_FILES).len(), 1);
    let _ = fs::remove_dir_all(&d);
}

// A hub that answers every revision with `stale` is asked twice, not until the time is up.
#[test]
fn a_hub_that_always_says_stale_is_not_asked_on() {
    let d = temp("stale");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    let asked = std::cell::Cell::new(0u64);
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &|_, _| {
        asked.set(asked.get() + 1);
        answer(
            409,
            &format!(
                r#"{{"ok":false,"error":"stale","rev":{}}}"#,
                asked.get() * 100
            ),
        )
    });
    assert_eq!(asked.get(), 2);
    assert!(r.stopped.contains("as old"), "{}", r.stopped);
    let _ = fs::remove_dir_all(&d);
}

// (F23-2) The hub does not confirm the votes' deletion: the events and complaints are deleted all the
// same, the key stays, the exit code says that something is left.
#[test]
fn votes_not_deleted_do_not_hold_up_the_events() {
    let d = temp("events");
    fs::write(d.join("salt"), "s").unwrap();
    let (base, bodies) = loopback_hub(200, r#"{"ok":true}"#);
    keyed(&d, &base);
    let req = crate::telemetry::ForgetRequest {
        public_ref: Some("T-7KQ4-M2XZ".into()),
        local: true,
        yes: true,
    };
    let out = crate::telemetry::forget_at(&hub_at(&base), &d, &req, |_| true);
    let text = out.lines.join("\n");
    assert!(bodies.try_recv().unwrap().contains("forget"));
    assert!(out.server_deleted && !d.join("salt").exists(), "{text}");
    assert_eq!(out.exit, 3, "{text}");
    assert!(key::key_present(&d));
    let _ = fs::remove_dir_all(&d);
}

// ---------------------------------------------------------------- release-0.2.24, handoff 02

/// One task folder with two replies to the same question, as `c3 consult` and `c3 findings` write it:
/// Grok's `F01-1` and `F01-2`, MiniMax's reply `ids`.
fn folder(findings: Value, ids: &[&str]) -> TaskRecords {
    let reply = |n: i64, engine: &str, model: &str, ids: &[&str]| {
        serde_json::json!({
            "n": n, "consult_id": format!("id-{n}"), "when": "2026-12-16T08:00:00Z", "purpose": "acceptance",
            "reviewer": {"provider": engine, "model": model, "engine": engine, "provider_config": {}},
            "coordinator": {"provider": "deepseek", "model": "deepseek-v4", "host": "unknown", "source": "explicit"},
            "brief_sha256": "b", "tree_sha256": "t", "base_commit": "c", "telemetry": "on",
            "structured": true, "verdict": if ids.is_empty() { "ACCEPT" } else { "HOLD" },
            "finding_ids": ids,
        })
    };
    TaskRecords {
        name: "t".into(),
        consults: vec![
            reply(1, "grok", "grok-4.7", &["F01-1", "F01-2"]),
            reply(2, "mcode", "minimax-m4", ids),
        ],
        findings: serde_json::from_value(findings).unwrap(),
        findings_file: true,
    }
}

/// A finding claimed major; `judged`: when the judge confirmed it.
fn claimed(id: &str, judged: &str) -> Value {
    let mut f = serde_json::json!({
        "id": id, "status": "proposed", "severity": "major",
        "history": [{"when": "2026-12-16T08:00:00Z", "status": "proposed", "by": "codex-consult", "by_model": ""}]
    });
    if !judged.is_empty() {
        f["judged"] = serde_json::json!({"severity": "major", "evidence": "ran it", "when": judged, "by_model": "deepseek-v4"});
        f["history"].as_array_mut().unwrap().push(serde_json::json!({
            "when": judged, "status": "proposed", "by": "coordinator", "by_model": "deepseek-v4", "severity": "major"
        }));
    }
    f
}

/// How many problems the newest outcome of the only case has (`None`: no case, or withdrawn).
fn units(dir: &Path) -> Option<u32> {
    let s = state::peek(dir).unwrap().unwrap_or_default();
    let c = s.cases.values().next()?;
    (!c.outcome.is_withdrawal()).then_some(c.outcome.units)
}

/// A hub that takes everything and counts what it was asked.
fn taking(asked: &std::cell::Cell<usize>) -> impl Fn(&str, Duration) -> Answer + '_ {
    move |body, _| {
        asked.set(asked.get() + 1);
        let b: Value = serde_json::from_str(body).unwrap();
        let p: Value = serde_json::from_str(b["payload"].as_str().unwrap()).unwrap();
        answer(
            200,
            &match p["kind"].as_str().unwrap() {
                "case" => format!(r#"{{"ok":true,"state":"stored","rev":{}}}"#, p["rev"]),
                _ => r#"{"ok":true,"deleted":{"cases":1}}"#.to_string(),
            },
        )
    }
}

/// A case sent to the hub `base` in a new home.
/// The votes under `d` are at the hub `base` from now on (a loopback hub of a test has a new port):
/// the key's second line and the hub the records name (R2).
fn rehome(d: &Path, base: &str) {
    key_names(d, base);
    let _lock = state::lock(d, Duration::from_secs(5)).unwrap();
    if let Ok(Some(mut s)) = state::peek(d) {
        if !s.hub.is_empty() {
            s.hub = base.into();
            state::save(d, &s).unwrap();
        }
    }
}

/// Only the key's second line names the hub `base` (the records still name theirs).
fn key_names(d: &Path, base: &str) {
    let k = fs::read_to_string(key::key_path(d)).unwrap();
    let seed = k.lines().next().unwrap();
    fs::write(key::key_path(d), format!("{seed}\n{base}\n")).unwrap();
}

/// The key of a first request to `base`, with the records bound to it.
fn keyed(d: &Path, base: &str) -> ArenaKey {
    let _lock = state::lock(d, Duration::from_secs(5)).unwrap();
    let (mut s, _) = state::load(d, &floor_text(now())).unwrap();
    let k = bind(d, &mut s, base).unwrap();
    state::save(d, &s).unwrap();
    k
}

fn sent_home(tag: &str, base: &str) -> PathBuf {
    let d = temp(tag);
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    let asked = std::cell::Cell::new(0);
    let r = send_due_in(&d, base, Duration::from_secs(30), &taking(&asked));
    assert_eq!(r.sent, 1, "{r:?}");
    d
}

// (F02-1) Only a reply whose entry says that its run had telemetry on enters a vote: an entry of an
// older C3 says nothing, also not when that run had it off.
#[test]
fn only_a_reply_known_to_have_run_with_telemetry_on_is_voted() {
    let mut t = folder(
        serde_json::json!([claimed("F01-1", "2026-12-16T09:00:00Z")]),
        &[],
    );
    assert!(read::read_task(&t)
        .iter()
        .any(|r| matches!(r.kind, Kind::Counted(_))));
    t.consults[1].as_object_mut().unwrap().remove("telemetry");
    let read = read::read_task(&t);
    assert!(read.iter().all(|r| r.kind == Kind::NotCounted), "{read:?}");
}

// (F02-2) A key that is gone is not replaced by another: the hub would keep the old voter's cases,
// and a deletion with the new key would call itself done.
#[test]
fn a_lost_key_is_never_replaced_in_silence() {
    let d = sent_home("newkey", BASE);
    fs::remove_file(key::key_path(&d)).unwrap();
    plan_one(&d, "2026-12-16T10:00:00.000Z", Kind::Counted(outcome(&[])));
    make_due(&d);
    let asked = std::cell::Cell::new(0);
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &taking(&asked));
    assert_eq!((asked.get(), key::key_present(&d)), (0, false), "{r:?}");
    assert!(r.stopped.contains("key"), "{r:?}");
    let code = link_and_wait(
        &d,
        BASE,
        &taking(&asked),
        Duration::from_millis(1),
        &mut |_| {},
    );
    assert_eq!((code, asked.get(), key::key_present(&d)), (1, 0, false));
    assert!(status_line(&d, &hub_at(BASE), true, None).contains("key"));
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    assert!(matches!(r, ForgetVotes::KeyLost(_)), "{r:?}");
    // a key of another voter in its place deletes its own votes and does not pass for the first one
    let d = sent_home("otherkey", BASE);
    fs::remove_file(key::key_path(&d)).unwrap();
    key::key_or_make(&d, BASE).unwrap();
    make_due(&d);
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    assert!(matches!(r, ForgetVotes::KeyLost(_)), "{r:?}");
}

// (F02-3) A later reply is no decision: a forgotten case does not come back with it.
#[test]
fn a_later_reply_does_not_bring_a_forgotten_case_back() {
    let d = temp("reply");
    let judged = || serde_json::json!([claimed("F01-1", "2026-12-16T09:00:00Z")]);
    plan_in(&d, &read::read_task(&folder(judged(), &[])), now()).unwrap();
    assert_eq!(units(&d), Some(1));
    keyed(&d, BASE);
    let asked = std::cell::Cell::new(0);
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    assert!(matches!(r, ForgetVotes::Deleted(_)), "{r:?}");
    let mut t = folder(judged(), &[]);
    let mut again = t.consults[1].clone();
    again["n"] = 3.into();
    again["consult_id"] = "id-3".into();
    again["when"] = (Utc::now() + chrono::Duration::minutes(5))
        .to_rfc3339()
        .into();
    t.consults.push(again);
    plan_in(&d, &read::read_task(&t), now()).unwrap();
    assert_eq!(units(&d), None);
    // a decision after the deletion does
    let later = (Utc::now() + chrono::Duration::minutes(5)).to_rfc3339();
    t.findings = serde_json::from_value(serde_json::json!([claimed("F01-1", &later)])).unwrap();
    plan_in(&d, &read::read_task(&t), now()).unwrap();
    assert_eq!(units(&d), Some(1));
    let _ = fs::remove_dir_all(&d);
}

// (F02-5) Two folders with the same replies, each with a judgment the other lacks: the newer one does
// not take the other's problem out of the vote; the folder that holds both is taken.
#[test]
fn a_newer_decision_does_not_hide_another_one() {
    let d = temp("diverged");
    let both = |x: &str, y: &str| {
        let f = serde_json::json!([claimed("F01-1", x), claimed("F01-2", y)]);
        read::read_task(&folder(f, &[]))
    };
    let (ten, eleven) = ("2026-12-16T10:00:00Z", "2026-12-16T11:00:00Z");
    plan_in(&d, &both(ten, ""), now()).unwrap();
    let proven = || {
        let s = state::peek(&d).unwrap().unwrap();
        let c = s.cases.values().next().unwrap();
        (c.outcome.units, c.decided.clone())
    };
    let before = proven();
    plan_in(&d, &both("", eleven), now()).unwrap();
    assert_eq!(proven(), before);
    plan_in(&d, &both(ten, eleven), now()).unwrap();
    assert_eq!(proven().0, 2);
    let _ = fs::remove_dir_all(&d);
}

// (F02-6) The deletion is recorded before anything can refuse it: what was asked to go is not sent
// once the address is right again.
#[test]
fn a_deletion_that_could_not_be_asked_stops_the_votes() {
    let d = temp("intent");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    keyed(&d, BASE);
    let asked = std::cell::Cell::new(0);
    let mut bad = hub_at(BASE);
    bad.error = "the intake URL is refused".into();
    let r = forget_in(&d, &bad, &taking(&asked));
    assert!(matches!(r, ForgetVotes::NotDeleted(_)), "{r:?}");
    send_due_in(&d, BASE, Duration::from_secs(30), &taking(&asked));
    assert_eq!(asked.get(), 0);
}

// (F06-1) A key file that holds no key is a lost key: nothing is sent, and `c3 forget-me` leads out -
// the file and the records are kept aside, what stays at the hub is said, votes start anew.
#[test]
fn a_key_file_that_holds_no_key_is_a_lost_key() {
    let d = sent_home("nokey", BASE);
    fs::write(key::key_path(&d), "not a key").unwrap();
    plan_one(&d, "2026-12-16T10:00:00.000Z", Kind::Counted(outcome(&[])));
    make_due(&d);
    let asked = std::cell::Cell::new(0);
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &taking(&asked));
    assert!(asked.get() == 0 && r.stopped.contains("is no key"), "{r:?}");
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    assert!(
        matches!(&r, ForgetVotes::KeyLost(l) if l.contains("is no key") && l.contains("1 case stays") && !l.contains("not a key")),
        "{r:?}"
    );
    assert_eq!(asked.get(), 0);
    assert!(!key::key_present(&d) && !to_forget(&d));
    let kept = fs::read_dir(&d).unwrap().flatten().find(|e| {
        e.file_name()
            .to_string_lossy()
            .starts_with("arena.key.no-key-")
    });
    assert_eq!(
        fs::read_to_string(kept.unwrap().path()).unwrap(),
        "not a key"
    );
    plan_one(&d, "2099-12-17T10:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &taking(&asked));
    assert_eq!((r.sent, asked.get()), (1, 1), "{r:?}");
    let _ = fs::remove_dir_all(&d);
}

// (F09-1) A key file that cannot be read at all keeps the deletion waiting: nothing is asked, the
// request is recorded, the line names the way out - and that way leads out.
#[test]
fn a_key_that_cannot_be_read_keeps_the_deletion_waiting() {
    let d = sent_home("unreadkey", BASE);
    fs::remove_file(key::key_path(&d)).unwrap();
    fs::create_dir(key::key_path(&d)).unwrap(); // reading it fails on every platform
    assert!(matches!(key::read_key(&d), key::KeyState::Unreadable(_)));
    let asked = std::cell::Cell::new(0);
    for _ in 0..2 {
        let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
        let (line, left) = r.line();
        let line = line.unwrap();
        assert!(matches!(r, ForgetVotes::NotDeleted(_)), "{r:?}");
        assert!(
            left && line.contains("cannot be read")
                && line.contains("remove the arena key by hand")
                && line.contains("no vote is sent"),
            "{line}"
        );
    }
    let mark = state::peek(&d).unwrap().unwrap().forget.unwrap();
    assert_eq!((asked.get(), mark.attempts), (0, 2));
    assert!(mark.last_error.contains("cannot be read"), "{mark:?}");
    fs::remove_dir(key::key_path(&d)).unwrap();
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    assert!(
        matches!(&r, ForgetVotes::KeyLost(l) if l.contains("1 case stays")),
        "{r:?}"
    );
    assert!(asked.get() == 0 && !to_forget(&d));
    let _ = fs::remove_dir_all(&d);
}

// (F09-2) A key file that holds no key is named in every outcome of the deletion that sets it aside,
// also without records or with records that sent nothing, and `c3 telemetry --status` lists it.
#[test]
fn a_key_file_set_aside_is_named_in_every_outcome() {
    let kept = |d: &Path| state::aside_files(d, key::NO_KEY_FILES);
    let asked = std::cell::Cell::new(0);
    // no records: they were here once, so what was sent with the key cannot be told
    let d = temp("norecords");
    fs::write(key::key_path(&d), "not a key").unwrap();
    assert!(to_forget(&d));
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    let name = kept(&d)[0].display().to_string();
    assert!(
        matches!(&r, ForgetVotes::KeyLost(l) if l.contains(&name) && l.contains("records that belonged to it are gone")),
        "{r:?}"
    );
    assert!(r.line().1);
    // the next votes count from now on
    let s = state::peek(&d).unwrap().unwrap();
    assert!(!s.floor.is_empty() && s.forget.is_none() && s.voter.is_empty());
    assert!(!to_forget(&d));
    assert!(
        status_lines(&d, &hub_at(BASE))
            .iter()
            .any(|l| l.contains("held no key") && l.contains(&name)),
        "{:?}",
        status_lines(&d, &hub_at(BASE))
    );
    let _ = fs::remove_dir_all(&d);
    // records that sent nothing
    let d = temp("nothingsent");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    fs::write(key::key_path(&d), "not a key").unwrap();
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    let name = kept(&d)[0].display().to_string();
    assert!(
        matches!(&r, ForgetVotes::Deleted(l) if l.contains(&name) && l.contains("No arena vote was sent")),
        "{r:?}"
    );
    assert_eq!(asked.get(), 0);
    let _ = fs::remove_dir_all(&d);
}

// (F09-3) A key file that holds no key and cannot be set aside stays in the way like one that does not
// read: the deletion is recorded and waits (no sentence about votes that may go), and removing the
// file leads out.
#[test]
fn a_key_file_that_cannot_be_set_aside_keeps_the_deletion_waiting() {
    let d = sent_home("stuckkey", BASE);
    fs::write(key::key_path(&d), "not a key").unwrap();
    let at = now();
    // the name it would get is taken by a directory: the rename fails on every platform
    let taken = d.join(format!("{}{}", key::NO_KEY_FILES, stamp(at)));
    fs::create_dir_all(taken.join("x")).unwrap();
    let asked = std::cell::Cell::new(0);
    let r = forget_in_at(&d, &hub_at(BASE), &taking(&asked), at);
    let line = r.line().0.unwrap();
    assert!(
        matches!(&r, ForgetVotes::NotDeleted(w) if w.contains("is no key") && w.contains("could not be set aside")),
        "{r:?}"
    );
    assert!(
        line.contains("remove the arena key by hand") && !line.contains("still can be"),
        "{line}"
    );
    assert!(asked.get() == 0 && key::key_present(&d));
    assert!(state::peek(&d).unwrap().unwrap().forget.is_some());
    fs::remove_file(key::key_path(&d)).unwrap();
    let r = forget_in_at(&d, &hub_at(BASE), &taking(&asked), at);
    assert!(
        matches!(&r, ForgetVotes::KeyLost(l) if l.contains("1 case stays")),
        "{r:?}"
    );
    assert!(asked.get() == 0 && !to_forget(&d));
    // what could not even be recorded says nothing of votes it cannot know
    let line = ForgetVotes::NotBegun("x".into(), false).line().0.unwrap();
    assert!(
        line.contains("a vote that could be sent before still can be")
            && !line.contains("may still be sent"),
        "{line}"
    );
    let _ = fs::remove_dir_all(&d);
}

// (F09-4) The key in an editor's spelling - a byte-order mark, capital digits - is the same key: its
// votes are deleted at the hub, it is not set aside as lost.
#[test]
fn a_key_in_another_spelling_deletes_its_votes() {
    let d = sent_home("spelling", BASE);
    let text = fs::read_to_string(key::key_path(&d)).unwrap();
    let (seed, hub) = text.trim_end().split_once('\n').unwrap();
    fs::write(
        key::key_path(&d),
        format!("\u{feff}{}\r\n{hub}\r\n", seed.to_uppercase()),
    )
    .unwrap();
    let asked = std::cell::Cell::new(0);
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    assert!(
        matches!(&r, ForgetVotes::Deleted(l) if l.contains("1 case(s)")),
        "{r:?}"
    );
    assert!(asked.get() == 1 && !key::key_present(&d));
    assert!(state::aside_files(&d, key::NO_KEY_FILES).is_empty());
    let _ = fs::remove_dir_all(&d);
}

// (F09-5) The key names a hub that is gone for good: every repeat waits, the line names the way out,
// and it leads out.
#[test]
fn a_deletion_at_a_hub_that_is_gone_names_the_way_out() {
    const GONE: &str = "http://127.0.0.1:10/T";
    let d = sent_home("gonehub", BASE);
    rehome(&d, GONE);
    let asked = std::cell::Cell::new(0);
    for _ in 0..2 {
        let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
        let line = r.line().0.unwrap();
        assert!(
            matches!(&r, ForgetVotes::NotDeleted(w) if w.contains(GONE)),
            "{r:?}"
        );
        assert!(line.contains("remove the arena key by hand"), "{line}");
    }
    assert!(asked.get() == 0 && key::key_present(&d));
    fs::remove_file(key::key_path(&d)).unwrap();
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    assert!(
        matches!(&r, ForgetVotes::KeyLost(l) if l.contains("1 case stays")),
        "{r:?}"
    );
    assert!(asked.get() == 0 && !to_forget(&d));
    let _ = fs::remove_dir_all(&d);
}

// (F12-1) The hub confirmed and the records could not be emptied here: the line does not send the user
// to remove the key (the next run would then call deleted votes left), it says that the next
// `c3 forget-me` finishes it - and it does.
#[test]
fn a_deletion_the_hub_confirmed_is_finished_by_the_next_run() {
    let d = sent_home("confirmed", BASE);
    let (path, bak) = (state::state_path(&d), d.join("records.bak"));
    // while the hub answers, the records stop reading
    let confirm = |_: &str, _: Duration| {
        fs::rename(&path, &bak).unwrap();
        fs::create_dir(&path).unwrap();
        answer(200, r#"{"ok":true,"deleted":{"cases":1}}"#)
    };
    let r = forget_in(&d, &hub_at(BASE), &confirm);
    let (line, open) = r.line();
    let line = line.unwrap();
    assert!(
        matches!(&r, ForgetVotes::Unfinished(w) if w.contains("the hub deleted the votes (1 case(s))")),
        "{r:?}"
    );
    assert!(
        open && line.contains("the next c3 forget-me finishes it")
            && line.contains("no vote is sent")
            && !line.contains("by hand"),
        "{line}"
    );
    fs::remove_dir(&path).unwrap();
    fs::rename(&bak, &path).unwrap();
    assert!(key::key_present(&d) && forget_pending(&d));
    let again = FakeHub::new(vec![answer(200, r#"{"ok":true,"deleted":{"cases":0}}"#)]);
    let r = forget_in(&d, &hub_at(BASE), &|b, t| again.post(b, t));
    assert!(matches!(r, ForgetVotes::Deleted(_)), "{r:?}");
    assert!(!key::key_present(&d) && !to_forget(&d));
    let _ = fs::remove_dir_all(&d);
}

// (F12-2) A key that cannot be read, without any records: the deletion waits; once the key is removed
// by hand the line says that the records are gone - not that they do not read - and names no file of
// ids, for there is none.
#[test]
fn a_lost_key_without_records_names_no_file_of_ids() {
    let d = temp("nothingleft");
    fs::create_dir(key::key_path(&d)).unwrap();
    let asked = std::cell::Cell::new(0);
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    assert!(matches!(r, ForgetVotes::NotDeleted(_)), "{r:?}");
    fs::remove_dir(key::key_path(&d)).unwrap();
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    assert!(
        matches!(&r, ForgetVotes::KeyLost(l) if l.contains("records that belonged to it are gone")
            && !l.contains("do not read") && !l.contains("ids are in")),
        "{r:?}"
    );
    assert!(state::aside_files(&d, state::LEFT_FILES).is_empty());
    assert!(asked.get() == 0 && !to_forget(&d));
    let _ = fs::remove_dir_all(&d);
}

// (F12-4) A repeat that cannot go on while an earlier request is recorded says so: no vote is sent,
// and nothing claims that the request is not recorded.
#[test]
fn a_repeat_that_cannot_go_on_names_the_request_still_recorded() {
    let d = sent_home("repeat", BASE);
    let down = FakeHub::new(vec![answer(502, "")]);
    let r = forget_in(&d, &hub_at(BASE), &|b, t| down.post(b, t));
    assert!(matches!(r, ForgetVotes::NotDeleted(_)), "{r:?}");
    fs::remove_file(key::key_path(&d)).unwrap();
    // the name of the copy of the records is taken by a directory: it cannot be made
    let at = now();
    let taken = d.join(format!("{}{}.json", state::LEFT_FILES, stamp(at)));
    fs::create_dir_all(taken.join("x")).unwrap();
    let asked = std::cell::Cell::new(0);
    let r = forget_in_at(&d, &hub_at(BASE), &taking(&asked), at);
    let line = r.line().0.unwrap();
    assert!(matches!(&r, ForgetVotes::NotBegun(_, true)), "{r:?}");
    assert!(
        line.contains("the request is recorded, so no vote is started from now on")
            && !line.contains("could not be recorded"),
        "{line}"
    );
    assert!(forget_pending(&d));
    fs::remove_dir_all(&taken).unwrap();
    let r = forget_in_at(&d, &hub_at(BASE), &taking(&asked), at);
    assert!(
        matches!(&r, ForgetVotes::KeyLost(l) if l.contains("1 case stays")),
        "{r:?}"
    );
    assert!(asked.get() == 0 && !to_forget(&d));
    // (A) the request that was recorded is taken off with the deletion
    assert!(!d.join(FORGET_OWED).exists());
    let _ = fs::remove_dir_all(&d);
}

// (F12-5) A key that only confirmed a GitHub account and is lost: no case stays, the confirmation
// does - said, with the file that names the voter, and the votes count as not settled.
#[test]
fn a_lost_key_that_only_confirmed_github_is_said() {
    let d = temp("onlygithub");
    let voter = keyed(&d, BASE).voter();
    fs::remove_file(key::key_path(&d)).unwrap();
    let asked = std::cell::Cell::new(0);
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    assert!(
        matches!(&r, ForgetVotes::KeyLost(l) if l.contains("0 cases stay") && l.contains("GitHub confirmation")),
        "{r:?}"
    );
    assert!(r.line().1 && asked.get() == 0);
    let aside = state::aside_files(&d, state::LEFT_FILES);
    assert!(fs::read_to_string(&aside[0]).unwrap().contains(&voter));
    let _ = fs::remove_dir_all(&d);
}

// (F02-7) A local cleanup that is finished later does not hide that the votes are still there.
#[test]
fn a_finished_cleanup_still_settles_the_votes() {
    let d = sent_home("cleanup", BASE);
    fs::write(d.join("salt"), "s").unwrap();
    let req = crate::telemetry::ForgetRequest {
        public_ref: None,
        local: true,
        yes: true,
    };
    // the votes are at the hub that is asked
    let at = |base: &str| rehome(&d, base);
    let (down, _) = loopback_hub(503, "");
    at(&down);
    let busy = |_: &Path| Err(std::io::Error::other("busy"));
    let out = crate::telemetry::forget_with(&hub_at(&down), &d, &req, |_| true, &busy);
    assert_ne!(out.exit, 0, "{:?}", out.lines);
    let (down, asked) = loopback_hub(503, "");
    at(&down);
    let out = crate::telemetry::forget_at(&hub_at(&down), &d, &req, |_| true);
    let text = out.lines.join("\n");
    assert_eq!(out.exit, 3, "{text}");
    assert!(
        asked.try_recv().is_ok() && text.contains("arena votes"),
        "{text}"
    );
    let _ = fs::remove_dir_all(&d);
}

// (F02-8) The votes of one state are at one hub: another one gets none, and cannot end the deletion.
#[test]
fn the_votes_stay_with_the_hub_that_has_them() {
    const OTHER: &str = "http://127.0.0.1:10/T";
    let d = sent_home("twohubs", BASE);
    plan_one(&d, "2026-12-16T10:00:00.000Z", Kind::Counted(outcome(&[])));
    make_due(&d);
    let asked = std::cell::Cell::new(0);
    let r = send_due_in(&d, OTHER, Duration::from_secs(30), &taking(&asked));
    assert!(asked.get() == 0 && r.stopped.contains(BASE), "{r:?}");
    let r = forget_in(&d, &hub_at(OTHER), &taking(&asked));
    assert!(
        matches!(&r, ForgetVotes::NotDeleted(w) if w.contains(BASE)),
        "{r:?}"
    );
    assert!(asked.get() == 0 && key::key_present(&d));
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    assert!(matches!(r, ForgetVotes::Deleted(_)), "{r:?}");
    let _ = fs::remove_dir_all(&d);
}

// (F02-10) A case whose judgment was taken back is withdrawn also while a model of it must not be
// named: a withdrawal names nobody.
#[test]
fn a_withdrawal_names_no_model() {
    let d = sent_home("names", BASE);
    plan_one(&d, "2026-12-16T10:00:00.000Z", Kind::Waits("why".into()));
    plan_one(&d, "2026-12-16T11:00:00.000Z", Kind::NotCounted);
    make_due(&d);
    let hub = FakeHub::new(vec![answer(
        200,
        r#"{"ok":true,"state":"withdrawn","rev":2}"#,
    )]);
    send_due_in(&d, BASE, Duration::from_secs(30), &|b, t| hub.post(b, t));
    let p: Value = serde_json::from_str(&hub.payloads()[0]).unwrap();
    assert_eq!(
        (&p["units"], &p["players"]),
        (&0.into(), &serde_json::json!([]))
    );
    let _ = fs::remove_dir_all(&d);
}

// (F02-11) An answer about another revision, or one that names none, is not the answer.
#[test]
fn an_answer_counts_only_for_the_revision_it_names() {
    let wrong = r#"{"ok":true,"state":"stored","rev":7}"#;
    let none = r#"{"ok":true,"state":"stored"}"#;
    for (status, body) in [(200, wrong), (200, none), (202, STORED)] {
        let d = temp("wrongrev");
        plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
        make_due(&d);
        let hub = FakeHub::new(vec![answer(status, body)]);
        let r = send_due_in(&d, BASE, Duration::from_secs(30), &|b, t| hub.post(b, t));
        assert!(r.sent == 0 && !r.stopped.is_empty(), "{r:?}");
        let s = state::peek(&d).unwrap().unwrap();
        assert_eq!(s.cases["d1"].votes[0].state, DUE);
        let _ = fs::remove_dir_all(&d);
    }
}

// (F02-12) The votes do not hold up the events, and a busy state does not hold up the command.
#[test]
fn votes_and_events_do_not_wait_for_each_other() {
    let d = temp("apart");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    let free = std::cell::Cell::new(false);
    send_due_in(&d, BASE, Duration::from_secs(30), &|_, _| {
        free.set(matches!(
            lock_within(&d.join(FLUSH_LOCK), Duration::ZERO),
            Ok(Some(_))
        ));
        answer(200, STORED)
    });
    assert!(free.get(), "the events' sender is held up by a vote");
    let _held = state::lock(&d, Duration::ZERO).unwrap();
    let t0 = Instant::now();
    let again = read(
        "d1",
        "2026-12-16T10:00:00.000Z",
        Kind::Counted(outcome(&[])),
    );
    assert!(plan_in(&d, &[again], now()).is_err());
    // (R5) the plan waits PLAN_WAIT at most, then owes its task one
    assert!(
        t0.elapsed() < PLAN_WAIT + Duration::from_secs(1),
        "{:?}",
        t0.elapsed()
    );
    let _ = fs::remove_dir_all(&d);
}

// (F02-14) The question names everything that is deleted, also at the hub, before it is answered.
#[test]
fn the_local_question_names_the_votes_at_the_hub() {
    let d = sent_home("question", BASE);
    let asked = RefCell::new(String::new());
    let req = crate::telemetry::ForgetRequest {
        public_ref: None,
        local: true,
        yes: false,
    };
    let out = crate::telemetry::forget_at(&hub_at(BASE), &d, &req, |q| {
        *asked.borrow_mut() = q.to_string();
        false
    });
    let q = asked.borrow().clone();
    assert!(q.contains("arena votes") && q.contains(BASE), "{q}");
    assert!(out.exit == 1 && key::key_present(&d));
    let _ = fs::remove_dir_all(&d);
}

// A key lost with a state that does not read: the line names the file that holds the case ids, and no
// vote goes out under a new key before that.
#[test]
fn a_lost_key_and_an_unread_state_name_the_file_with_the_ids() {
    let d = sent_home("bothlost", BASE);
    fs::remove_file(key::key_path(&d)).unwrap();
    let ids = fs::read_to_string(state::state_path(&d)).unwrap();
    fs::write(state::state_path(&d), format!("{ids} and more")).unwrap();
    plan_one(&d, "2099-12-16T10:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    let asked = std::cell::Cell::new(0);
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &taking(&asked));
    assert_eq!((asked.get(), key::key_present(&d)), (0, false), "{r:?}");
    assert!(status_lines(&d, &hub_at(BASE))
        .join("\n")
        .contains("arena key  : gone"));
    let unread = state::aside_files(&d, state::UNREAD_FILES);
    assert_eq!(unread.len(), 1);
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    let name = unread[0].display().to_string();
    assert!(
        matches!(&r, ForgetVotes::KeyLost(l) if l.contains(&name)),
        "{r:?}"
    );
    let _ = fs::remove_dir_all(&d);
}

// A case that waited and has no duel any more stays known: an older copy of its records, where it
// still counts, makes no vote of it.
#[test]
fn a_case_that_waited_is_not_voted_from_older_records() {
    let d = temp("waited");
    let (ten, eleven) = ("2026-12-16T10:00:00.000Z", "2026-12-16T11:00:00.000Z");
    plan_one(&d, ten, Kind::Waits("why".into()));
    plan_one(&d, eleven, Kind::NotCounted);
    plan_one(&d, ten, Kind::Counted(outcome(&[1])));
    let s = state::peek(&d).unwrap().unwrap();
    assert!(s.waiting.is_empty() && state::due_votes(&s).next().is_none());
    plan_one(&d, "2026-12-16T12:00:00.000Z", Kind::Counted(outcome(&[1])));
    let s = state::peek(&d).unwrap().unwrap();
    assert_eq!(state::due_votes(&s).count(), 1);
    let _ = fs::remove_dir_all(&d);
}

// (F04-1 of release-0.2.24) The line of `c3 arena` says why nothing goes: another hub, a refused one.
#[test]
fn another_hub_is_said_in_the_line() {
    const OTHER: &str = "http://127.0.0.1:10/T";
    let d = sent_home("otherline", BASE);
    plan_one(&d, "2026-12-16T10:00:00.000Z", Kind::Counted(outcome(&[])));
    make_due(&d);
    let line = status_line(&d, &hub_at(OTHER), true, None);
    assert!(
        line.contains(&format!("are at {BASE}, not at {OTHER}")),
        "{line}"
    );
    assert!(!sender_due(&d, &hub_at(OTHER), true, now()));
    let mut bad = hub_at("");
    bad.error = "the intake URL is refused".into();
    let line = status_line(&d, &bad, true, None);
    assert!(line.contains("the intake URL is refused"), "{line}");
    assert!(sender_due(&d, &hub_at(BASE), true, now()));
    let line = status_line(&d, &hub_at(BASE), true, None);
    assert!(!line.contains("none is"), "{line}");
    let _ = fs::remove_dir_all(&d);
}

// (F04-2, F04-3) The records are gone or do not read while the key is there: the ids of the cases at
// the hub are lost, so nothing is sent under new ones; the deletion goes to the hub the key names,
// not to the one at hand, and then votes start anew.
#[test]
fn a_key_without_its_records_sends_nothing_until_the_deletion() {
    const OTHER: &str = "http://127.0.0.1:10/T";
    for gone in [false, true] {
        let d = sent_home("norecords", BASE);
        if gone {
            fs::remove_file(state::state_path(&d)).unwrap();
        } else {
            fs::write(state::state_path(&d), "{").unwrap();
        }
        let asked = std::cell::Cell::new(0);
        for _ in 0..2 {
            plan_one(&d, "2099-12-16T10:00:00.000Z", Kind::Counted(outcome(&[1])));
            make_due(&d);
            let r = send_due_in(&d, BASE, Duration::from_secs(30), &taking(&asked));
            assert!(asked.get() == 0 && r.stopped.contains("records"), "{r:?}");
        }
        let line = status_line(&d, &hub_at(BASE), true, None);
        assert!(line.contains("gone or did not read"), "{line}");
        let r = forget_in(&d, &hub_at(OTHER), &taking(&asked));
        assert!(
            matches!(&r, ForgetVotes::NotDeleted(l) if l.contains(BASE)),
            "{r:?}"
        );
        assert!(asked.get() == 0 && key::key_present(&d));
        let hub = FakeHub::new(vec![answer(200, r#"{"ok":true,"deleted":{"cases":1}}"#)]);
        let r = forget_in(&d, &hub_at(BASE), &|b, t| hub.post(b, t));
        assert!(matches!(r, ForgetVotes::Deleted(_)), "{r:?}");
        assert!(!key::key_present(&d) && !to_forget(&d));
        plan_one(&d, "2099-12-17T10:00:00.000Z", Kind::Counted(outcome(&[1])));
        make_due(&d);
        let r = send_due_in(&d, BASE, Duration::from_secs(30), &taking(&asked));
        assert_eq!((r.sent, asked.get()), (1, 1), "{r:?}");
        let _ = fs::remove_dir_all(&d);
    }
}

// ---------------------------------------------------------------- release-0.2.24, handoff 13

// (F13-1) A local deletion whose votes' part could not even begin and whose cleanup failed does not
// end, when retried, with exit 0 while the arena key is still there and the hub was never asked.
#[test]
fn a_retried_cleanup_does_not_skip_votes_whose_deletion_never_began() {
    let d = sent_home("notbegun", BASE);
    fs::write(d.join("salt"), "s").unwrap();
    let (base, bodies) = loopback_hub(200, r#"{"ok":true,"deleted":{"cases":1}}"#);
    rehome(&d, &base);
    let req = crate::telemetry::ForgetRequest {
        public_ref: None,
        local: true,
        yes: true,
    };
    // a vote due when the deletion is asked for
    plan_one(&d, "2026-12-16T10:00:00.000Z", Kind::Counted(outcome(&[])));
    make_due(&d);
    assert!(sender_due(&d, &hub_at(&base), true, now()));
    let busy = |_: &Path| Err(std::io::Error::other("busy"));
    let first = {
        // another holder keeps the vote state's lock through the whole first attempt
        let _held = state::lock(&d, Duration::ZERO).unwrap();
        crate::telemetry::forget_with(&hub_at(&base), &d, &req, |_| true, &busy)
    };
    assert_ne!(first.exit, 0, "{:?}", first.lines);
    // the trigger as the finding states it: nothing asked, no mark, a cleanup left to finish - and
    // (A) the request recorded without the lock
    assert!(bodies.try_recv().is_err(), "{:?}", first.lines);
    assert!(state::peek(&d).unwrap().unwrap().forget.is_none());
    assert!(crate::telemetry::pending_deletion_in(&d).is_some_and(|p| p.cleanup_due()));
    assert!(d.join(FORGET_OWED).is_file(), "{:?}", first.lines);
    // (F15-1) a flush finishes the cleanup: no vote goes, neither by it nor by a sender after it
    let flushed = crate::telemetry::spool::Spool::new(&d, base.clone()).flush_recorded();
    assert!(
        crate::telemetry::pending_deletion_in(&d).is_none(),
        "{flushed:?}"
    );
    let asked = std::cell::Cell::new(0);
    assert!(!sender_due(&d, &hub_at(&base), true, now()));
    let r = send_due_in(&d, &base, Duration::from_secs(30), &taking(&asked));
    assert!(r.sent == 0 && asked.get() == 0, "{r:?}");
    // the retry asks the hub and ends settled
    let out = crate::telemetry::forget_at(&hub_at(&base), &d, &req, |_| true);
    let text = out.lines.join("\n");
    let forget = bodies
        .try_recv()
        .ok()
        .map(|b| serde_json::from_str::<Value>(&b).unwrap()["payload"].clone());
    assert_eq!(
        forget,
        Some(Value::String(FORGET_PAYLOAD.into())),
        "exit {}\n{text}",
        out.exit
    );
    assert!(
        out.exit == 0 && !key::key_present(&d) && !to_forget(&d),
        "exit {}, key kept: {}\n{text}",
        out.exit,
        key::key_present(&d)
    );
    let _ = fs::remove_dir_all(&d);
}

// (F15-1, F15-4) A request that cannot even be recorded stops the forget: nothing is asked or removed,
// and it says so.
#[test]
fn a_request_that_cannot_be_recorded_stops_the_forget() {
    let d = sent_home("unrecorded", BASE);
    fs::write(d.join("salt"), "s").unwrap();
    fs::create_dir_all(d.join(FORGET_OWED).join("x")).unwrap();
    let asked = std::cell::Cell::new(0);
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    let line = r.line().0.unwrap();
    assert!(matches!(&r, ForgetVotes::NotBegun(_, false)), "{r:?}");
    assert!(
        line.contains("could not be recorded") && line.contains(FORGET_OWED),
        "{line}"
    );
    assert!(asked.get() == 0 && state::peek(&d).unwrap().unwrap().forget.is_none());
    let req = crate::telemetry::ForgetRequest {
        public_ref: None,
        local: true,
        yes: true,
    };
    let out =
        crate::telemetry::forget_with(&hub_at(BASE), &d, &req, |_| true, &|p| fs::remove_file(p));
    let text = out.lines.join("\n");
    assert_eq!(out.exit, 1, "{text}");
    assert!(text.contains("nothing else was asked or removed"), "{text}");
    assert!(d.join("salt").exists(), "{text}");
    assert!(
        crate::telemetry::pending_deletion_in(&d).is_none(),
        "{text}"
    );
    // (F19-6) without a reference the same: a plain failure (nothing is recorded that waits), and
    // the line names the way out
    let (exit, lines) = forget_alone(&hub_at(BASE), &d);
    assert_eq!(exit, 1, "{lines:?}");
    assert!(
        lines
            .concat()
            .contains("remove or rename what is in its way"),
        "{lines:?}"
    );
    let _ = fs::remove_dir_all(&d);
}

// (F19-5, F19-7) What a forget says of the events and complaints when it stops after the votes'
// part: "nothing else" once that part said something, the old words when it had nothing to say.
#[test]
fn a_forget_that_stops_after_the_votes_part_says_nothing_else() {
    let req = crate::telemetry::ForgetRequest {
        public_ref: None,
        local: true,
        yes: true,
    };
    let stopped = |d: &Path| {
        // a salt that cannot be read stops the forget after its locks
        fs::create_dir_all(d.join("salt")).unwrap();
        let out = crate::telemetry::forget_with(&hub_at(BASE), d, &req, |_| true, &|p| {
            fs::remove_file(p)
        });
        assert_eq!(out.exit, 1, "{:?}", out.lines);
        out.lines.join("\n")
    };
    let d = sent_home("nothingelse", BASE);
    let text = stopped(&d);
    assert!(
        text.contains("nothing else was sent and nothing else removed - the salt"),
        "{text}"
    );
    assert!(key::key_present(&d), "{text}");
    let e = temp("nothingplain");
    let text = stopped(&e);
    assert!(
        text.contains("nothing was sent and nothing removed - the salt"),
        "{text}"
    );
    for d in [d, e] {
        let _ = fs::remove_dir_all(&d);
    }
}

// (F13-2) A key known not to be the one the records were sent with deletes nothing: no signed
// `forget` goes out with it.
#[test]
fn a_foreign_key_sends_no_forget() {
    let a = sent_home("voter-a", BASE);
    let b = sent_home("voter-b", BASE);
    fs::copy(key::key_path(&b), key::key_path(&a)).unwrap();
    let b_public = match key::read_key(&b) {
        key::KeyState::Key(k) => k.public_hex(),
        other => panic!("{other:?}"),
    };
    let hub = FakeHub::new(vec![answer(200, r#"{"ok":true,"deleted":{"cases":1}}"#)]);
    let r = forget_in(&a, &hub_at(BASE), &|x, t| hub.post(x, t));
    let signed_by_b = hub
        .bodies
        .borrow()
        .iter()
        .filter(|body| body["key"].as_str() == Some(b_public.as_str()))
        .count();
    assert!(
        hub.bodies.borrow().is_empty(),
        "{} request(s), {signed_by_b} signed by B's key, payloads {:?}; {r:?}",
        hub.bodies.borrow().len(),
        hub.payloads()
    );
    // (R1) it ends as a lost key: A's case is said to stay, the other key is kept aside and listed
    assert!(
        matches!(&r, ForgetVotes::KeyLost(l) if l.contains("1 case stays") && l.contains(key::OTHER_KEY_FILES)),
        "{r:?}"
    );
    assert!(
        status_lines(&a, &hub_at(BASE))
            .iter()
            .any(|l| l.contains("a key that was not the votes' own is kept as")),
        "{:?}",
        status_lines(&a, &hub_at(BASE))
    );
    let _ = fs::remove_dir_all(&a);
    let _ = fs::remove_dir_all(&b);
}

// (F13-3) A key whose hub line was changed does not end the deletion at that other hub: a hub that
// deletes nothing there is no deletion of what was sent, and the key stays.
#[test]
fn a_changed_hub_line_does_not_end_the_deletion_elsewhere() {
    const OTHER: &str = "http://127.0.0.1:10/T";
    let d = sent_home("hubline", BASE);
    key_names(&d, OTHER);
    let hub = FakeHub::new(vec![answer(200, r#"{"ok":true,"deleted":{"cases":0}}"#)]);
    let r = forget_in(&d, &hub_at(OTHER), &|b, t| hub.post(b, t));
    assert!(
        !matches!(r, ForgetVotes::Deleted(_)) && key::key_present(&d),
        "{r:?}; key kept: {}",
        key::key_present(&d)
    );
    let _ = fs::remove_dir_all(&d);
}

// (F13-4) A link cut and made again in an older copy of the records does not bring back a judgment
// the case already knew to be taken back.
#[test]
fn a_relink_in_an_older_folder_does_not_bring_a_judgment_back() {
    let d = temp("relink");
    let (t0, t1, t2) = (
        "2026-12-16T09:00:00Z",
        "2026-12-16T09:30:00Z",
        "2026-12-16T10:00:00Z",
    );
    let (t3, t4, t5) = (
        "2026-12-16T11:00:00Z",
        "2026-12-16T12:00:00Z",
        "2026-12-16T13:00:00Z",
    );
    let event = |when: &str, member: &str, value: &str| {
        let mut e = serde_json::json!({
            "when": when, "status": "proposed", "by": "coordinator", "by_model": "deepseek-v4"
        });
        e[member] = value.into();
        e
    };
    // X: Grok's F01-1, claimed major, with its link events (`--same-as`, `none` cuts it); Y: F05-1,
    // a finding of the task that no reply of the case names
    let x = |links: &[(&str, &str)]| {
        let mut f = claimed("F01-1", "");
        for &(when, to) in links {
            let e = event(when, "same_as", to);
            f["history"].as_array_mut().unwrap().push(e);
        }
        match links.last() {
            Some((_, to)) if *to != "none" => f["same_as"] = (*to).into(),
            _ => {}
        }
        f
    };
    let y_major = claimed("F05-1", t1);
    let mut y_taken_back = y_major.clone();
    y_taken_back.as_object_mut().unwrap().remove("judged");
    let e = event(t2, "severity", "none");
    y_taken_back["history"].as_array_mut().unwrap().push(e);
    let plan = |x: Value, y: &Value| {
        let read = read::read_task(&folder(serde_json::json!([x, y]), &[]));
        plan_in(&d, &read, now()).unwrap();
    };
    // both folders: X is Y's problem, Y judged major - Grok proved it; sent
    plan(x(&[(t0, "F05-1")]), &y_major);
    assert_eq!(units(&d), Some(1));
    make_due(&d);
    let asked = std::cell::Cell::new(0);
    send_due_in(&d, BASE, Duration::from_secs(30), &taking(&asked));
    assert_eq!(asked.get(), 1);
    // folder A: Y's judgment is taken back - withdrawn; then X's link is cut
    plan(x(&[(t0, "F05-1")]), &y_taken_back);
    assert_eq!(units(&d), None);
    plan(x(&[(t0, "F05-1"), (t3, "none")]), &y_taken_back);
    assert_eq!(units(&d), None);
    // folder B still holds Y as judged at t1; it cuts the link and makes it again, later
    plan(x(&[(t0, "F05-1"), (t4, "none"), (t5, "F05-1")]), &y_major);
    let s = state::peek(&d).unwrap().unwrap();
    let c = s.cases.values().next().unwrap();
    assert_eq!(
        units(&d),
        None,
        "the judgment of F05-1 taken back at {t2} came back from a folder that knows it as of {t1}: outcome {:?}, known marks {:?}, revisions {:?}",
        c.outcome,
        c.known.marks,
        c.votes.iter().map(|v| (v.rev, v.state.as_str())).collect::<Vec<_>>()
    );
    let _ = fs::remove_dir_all(&d);
}

// (F13-5) Records that lost their cases (the rest still reads and names the voter) send no case a
// second time under a new id.
#[test]
fn records_without_their_cases_send_no_case_under_a_new_id() {
    let d = sent_home("nocases", BASE);
    let first = state::peek(&d).unwrap().unwrap().cases["d1"].case.clone();
    let mut j: Value =
        serde_json::from_str(&fs::read_to_string(state::state_path(&d)).unwrap()).unwrap();
    j.as_object_mut().unwrap().remove("cases");
    fs::write(
        state::state_path(&d),
        serde_json::to_string_pretty(&j).unwrap(),
    )
    .unwrap();
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    let hub = FakeHub::new(vec![answer(200, STORED)]);
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &|b, t| hub.post(b, t));
    assert!(
        hub.payloads().is_empty(),
        "the case sent as {first} went out again: {:?} ({r:?})",
        hub.payloads()
    );
    let _ = fs::remove_dir_all(&d);
}

// (F13-6) A local-only confirmation does not grow into a deletion at the hub: whenever the hub gets a
// request, the question that was answered named the arena votes and that hub (R7) - also when an
// arena key was bound only while the question was open.
#[test]
fn a_local_confirmation_does_not_reach_the_hub_it_did_not_name() {
    let d = temp("scope");
    fs::write(d.join("salt"), "s").unwrap();
    let (base, bodies) = loopback_hub(200, r#"{"ok":true,"deleted":{"cases":0}}"#);
    assert!(!to_forget(&d));
    let req = crate::telemetry::ForgetRequest {
        public_ref: None,
        local: true,
        yes: false,
    };
    let question = RefCell::new(String::new());
    let out = crate::telemetry::forget_at(&hub_at(&base), &d, &req, |q| {
        *question.borrow_mut() = q.to_string();
        // another process binds an arena key while the question is open
        keyed(&d, &base);
        true
    });
    let reached: Option<Value> = bodies
        .try_recv()
        .ok()
        .map(|b| serde_json::from_str::<Value>(&b).unwrap()["payload"].clone());
    let named = {
        let q = question.borrow();
        q.contains("arena votes") && q.contains(&base)
    };
    assert!(
        reached.is_none() || named,
        "asked {:?}, the hub got the payload {reached:?}; {:?}",
        question.borrow(),
        out.lines
    );
    let _ = fs::remove_dir_all(&d);
}

// (F13-7) A deletion confirmed with a public reference and refused before anything was asked (the
// intake URL) still holds the votes back: none goes out once the URL is right again.
#[test]
fn a_refused_url_with_a_reference_still_holds_the_votes_back() {
    let d = temp("refurl");
    fs::write(d.join("salt"), "s").unwrap();
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    keyed(&d, BASE);
    // the reference `c3 forget-me` passes: the one it found stored (`newest_ref`)
    let req = crate::telemetry::ForgetRequest {
        public_ref: Some("T-7KQ4-M2XZ".into()),
        local: true,
        yes: true,
    };
    let refused = Hub {
        error: "the intake URL 'x' is not an absolute URL".into(),
        ..hub_at("")
    };
    let out = crate::telemetry::forget_at(&refused, &d, &req, |_| true);
    assert_ne!(out.exit, 0, "{:?}", out.lines);
    let asked = std::cell::Cell::new(0);
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &taking(&asked));
    assert_eq!(
        asked.get(),
        0,
        "{r:?}; the forget said {:?}; mark recorded: {}",
        out.lines,
        state::peek(&d).unwrap().unwrap().forget.is_some()
    );
    let _ = fs::remove_dir_all(&d);
}

// (F13-8; K3) A plan that could not run (the state's lock busy past its wait) lets no vote go that it
// was to withdraw: it is kept whole, and the sender it starts makes it before any vote.
#[test]
fn a_plan_that_timed_out_lets_no_vote_go_that_it_withdrew() {
    let d = temp("stalesender");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    assert!(sender_due(&d, &hub_at(BASE), true, now()));
    let withdrawn = read("d1", "2026-12-16T10:00:00.000Z", Kind::NotCounted);
    let planned = {
        let _held = state::lock(&d, Duration::ZERO).unwrap();
        plan_in(&d, &[withdrawn], now())
    };
    assert!(planned.is_err(), "{planned:?}");
    // the status says that a plan is kept; a sender starts to make it
    let line = status_line(&d, &hub_at(BASE), true, None);
    assert!(
        line.contains("1 plan(s) that could not be made are kept"),
        "{line}"
    );
    assert!(sender_due(&d, &hub_at(BASE), true, now()));
    let asked = std::cell::Cell::new(0);
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &taking(&asked));
    let s = state::peek(&d).unwrap().unwrap();
    assert_eq!(asked.get(), 0, "{r:?}");
    assert!(s.cases["d1"].outcome.is_withdrawal(), "{:?}", s.cases["d1"]);
    assert!(!d.join(OWED_DIR).read_dir().unwrap().any(|_| true));
    assert!(!sender_due(&d, &hub_at(BASE), true, now()));
    let _ = fs::remove_dir_all(&d);
}

// (F13-9) A deletion whose last step - the save that takes its mark off the records - failed is not
// settled, and the next `c3 forget-me` ends it. (K1) The deletion holds the state's lock to its end,
// so no other holder can make that last save fail any more: the records it leaves are made here.
#[test]
fn a_mark_that_could_not_be_taken_off_leaves_the_deletion_open() {
    let d = sent_home("markstays", BASE);
    let at = now();
    {
        let _lock = state::lock(&d, Duration::ZERO).unwrap();
        let (s, _) = state::load(&d, &floor_text(at)).unwrap();
        let mut left = emptied(&s, at);
        left.forget = Some(state::ForgetMark {
            since: time_text(at),
            attempts: 1,
            ..Default::default()
        });
        state::save(&d, &left).unwrap();
    }
    fs::remove_file(key::key_path(&d)).unwrap();
    assert!(forget_pending(&d) && to_forget(&d));
    // (R6) the next `c3 forget-me` ends it: no key, records with no voter and no tried case - the
    // mark goes, nothing is asked
    let asked = std::cell::Cell::new(0);
    let again = forget_in(&d, &hub_at(BASE), &taking(&asked));
    let s = state::peek(&d).unwrap().unwrap();
    // (F15-7) and says what it did: the mark goes, nothing claims that no vote was sent
    assert!(
        matches!(&again, ForgetVotes::Deleted(l) if l.starts_with("the mark of the deletion begun") && l.ends_with("is taken off; the records left name no vote"))
            && !again.line().1,
        "{again:?}"
    );
    assert!(s.forget.is_none() && s.voter.is_empty() && asked.get() == 0 && !to_forget(&d));
    let _ = fs::remove_dir_all(&d);
}

// (F13-10) Records that do not read hold no ids anyone has read: the lost-key line does not say that
// the voter id and the case ids are in them.
#[test]
fn records_that_do_not_read_are_not_said_to_hold_the_ids() {
    let mut claimed_ids = Vec::new();
    for content in ["{", ""] {
        let d = sent_home("truncated", BASE);
        fs::remove_file(key::key_path(&d)).unwrap();
        fs::write(state::state_path(&d), content).unwrap();
        let asked = std::cell::Cell::new(0);
        let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
        let line = r.line().0.unwrap_or_default();
        if line.contains("The voter id and the case ids are in") {
            claimed_ids.push(format!("records {content:?}: {line}"));
        }
        // (F20-10) nor does the status of what was kept
        for l in status_lines(&d, &hub_at(BASE)) {
            if l.contains("ids are in") && !l.contains("where it reads") {
                claimed_ids.push(format!("records {content:?}, status: {l}"));
            }
        }
        let _ = fs::remove_dir_all(&d);
    }
    assert!(claimed_ids.is_empty(), "{}", claimed_ids.join("\n"));
}

// (F13-11) A case whose only revision the hub refused is not one the hub keeps: the lost-key line
// does not state as a fact that it stays.
#[test]
fn a_refused_case_is_not_said_to_stay_at_the_hub() {
    let d = temp("refusedonly");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    let hub = FakeHub::new(vec![answer(
        400,
        r#"{"ok":false,"error":"players: 2..=32"}"#,
    )]);
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &|b, t| hub.post(b, t));
    assert_eq!((r.sent, r.refused), (0, 1), "{r:?}");
    fs::remove_file(key::key_path(&d)).unwrap();
    let asked = std::cell::Cell::new(0);
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    let line = r.line().0.unwrap_or_default();
    assert!(!line.contains("1 case stays"), "{line}");
    let _ = fs::remove_dir_all(&d);
}

// ---------------------------------------------------------------- release-0.2.24, handoff 16

// (F16-1) Records that do not read name no voter: the key here is the only witness of what was sent
// and still deletes it - but the line does not call that this installation's votes, and says what
// could not be checked.
#[test]
fn a_deletion_beside_records_that_do_not_read_says_what_it_could_not_check() {
    let d = sent_home("unreadkey", BASE);
    fs::write(state::state_path(&d), "{").unwrap();
    let asked = std::cell::Cell::new(0);
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    assert_eq!(asked.get(), 1, "the key deletes what it sent");
    let (line, left) = r.line();
    let line = line.unwrap_or_default();
    assert!(matches!(r, ForgetVotes::Deleted(_)) && !left, "{line}");
    assert!(!line.contains("this installation's arena votes"), "{line}");
    assert!(
        line.contains("whether they were made with this key cannot be told"),
        "{line}"
    );
    assert!(!key::key_present(&d));
    let _ = fs::remove_dir_all(&d);
}

// ---------------------------------------------------------------- release-0.2.24, handoff 15

// (F15-2; K3) A plan that could not be made is kept whole and made before the next one: a read taken
// before the decision whose plan failed does not undo it, and the vote of the newer outcome may go.
#[test]
fn a_kept_plan_is_made_before_an_older_read() {
    let d = temp("owednewer");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    let newer = read(
        "d1",
        "2026-12-16T10:00:00.000Z",
        Kind::Counted(outcome(&[])),
    );
    let planned = {
        let _held = state::lock(&d, Duration::ZERO).unwrap();
        plan_in(&d, &[newer], now())
    };
    assert!(planned.is_err(), "{planned:?}");
    // another process plans what it read before the decision
    let older = read(
        "d1",
        "2026-12-16T09:00:00.000Z",
        Kind::Counted(outcome(&[1])),
    );
    plan_in(&d, &[older], now()).unwrap();
    assert!(!d.join(OWED_DIR).read_dir().unwrap().any(|_| true));
    let s = state::peek(&d).unwrap().unwrap();
    assert_eq!(s.cases["d1"].outcome, outcome(&[]));
    make_due(&d);
    assert!(sender_due(&d, &hub_at(BASE), true, now()));
    let _ = fs::remove_dir_all(&d);
}

// (F15-2; K3) A decision on a task that gives no records holds the due votes of that task back - not
// those of another task - and the line says so; a read of the case taken ends it.
#[test]
fn a_decision_on_a_task_that_gives_no_read_holds_its_votes_back() {
    let d = temp("owedempty");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    let other = ReadCase {
        task: "u".into(),
        ..read(
            "d2",
            "2026-12-16T09:30:00.000Z",
            Kind::Counted(outcome(&[1])),
        )
    };
    plan_in(&d, &[other], now()).unwrap();
    make_due(&d);
    let r = plan_decision(&d, "t", &[], now());
    assert!(r.is_ok(), "{r:?}");
    let s = state::peek(&d).unwrap().unwrap();
    assert!(!s.cases["d1"].unread.is_empty() && s.cases["d2"].unread.is_empty());
    let due: Vec<&str> = state::due_votes(&s).map(|(d, _)| d.as_str()).collect();
    assert_eq!(due, vec!["d2"]);
    let line = status_line(&d, &hub_at(BASE), true, None);
    assert!(line.contains("1 case(s) held back"), "{line}");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    let s = state::peek(&d).unwrap().unwrap();
    assert!(s.cases["d1"].unread.is_empty());
    assert_eq!(state::due_votes(&s).count(), 2);
    let _ = fs::remove_dir_all(&d);
}

// ---------------------------------------------------------------- release-0.2.24, handoff 20

// (F20-5) A plan that could not be made is made before a later one: a later decision on another case
// of the same task does not let the vote go that the first was to withdraw.
#[test]
fn a_later_decision_on_another_case_does_not_settle_a_plan_not_made() {
    let d = temp("rc3");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    let failed = {
        let _held = state::lock(&d, Duration::ZERO).unwrap();
        let withdrawn = read("d1", "2026-12-16T10:00:00.000Z", Kind::NotCounted);
        plan_in(&d, &[withdrawn], now())
    };
    assert!(failed.is_err(), "{failed:?}");
    // another worktree: X as it was, and a case Y of the task decided later
    let x_old = read(
        "d1",
        "2026-12-16T09:00:00.000Z",
        Kind::Counted(outcome(&[1])),
    );
    let y = read(
        "d2",
        "2026-12-16T11:00:00.000Z",
        Kind::Counted(outcome(&[1])),
    );
    plan_in(&d, &[x_old, y], now()).unwrap();
    let s = state::peek(&d).unwrap().unwrap();
    assert!(s.cases["d1"].outcome.is_withdrawal(), "{:?}", s.cases["d1"]);
    assert!(state::due_votes(&s).all(|(dg, _)| dg != "d1"));
    let _ = fs::remove_dir_all(&d);
}

// (F20-6) A kept plan that does not read holds every vote back, and the report names its file.
#[test]
fn a_kept_plan_that_does_not_read_holds_every_vote_back() {
    let d = temp("owedbroken");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    let failed = {
        let _held = state::lock(&d, Duration::ZERO).unwrap();
        let withdrawn = read("d1", "2026-12-16T10:00:00.000Z", Kind::NotCounted);
        plan_in(&d, &[withdrawn], now())
    };
    assert!(failed.is_err(), "{failed:?}");
    let entries: Vec<PathBuf> = fs::read_dir(d.join(OWED_DIR))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| !p.file_name().unwrap().to_string_lossy().starts_with('.'))
        .collect();
    assert_eq!(entries.len(), 1, "{entries:?}");
    fs::write(&entries[0], "").unwrap();
    let name = entries[0]
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();
    let asked = std::cell::Cell::new(0);
    let r = send_due_in(&d, BASE, Duration::from_secs(30), &taking(&asked));
    assert!(asked.get() == 0 && r.line().contains(&name), "{r:?}");
    assert!(!sender_due(&d, &hub_at(BASE), true, now()));
    let lines = status_lines(&d, &hub_at(BASE)).join("\n");
    assert!(
        lines.contains(&name) && lines.contains("c3 forget-me"),
        "{lines}"
    );
    // what the line advises ends it
    forget_in(&d, &hub_at(BASE), &taking(&asked));
    assert!(!d.join(OWED_DIR).exists() && asked.get() == 0);
    let _ = fs::remove_dir_all(&d);
}

// (F20-7) A decision on a task whose records give no read holds the task's due votes back until a
// read of the case is taken.
#[test]
fn a_decision_whose_records_give_no_read_holds_the_tasks_votes() {
    let d = temp("noread");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    make_due(&d);
    assert!(sender_due(&d, &hub_at(BASE), true, now()));
    let empty = TaskRecords {
        name: "t".into(),
        consults: Vec::new(),
        findings: Vec::new(),
        findings_file: true,
    };
    let planned = plan_decision(&d, "t", &[empty], now());
    assert!(!sender_due(&d, &hub_at(BASE), true, now()), "{planned:?}");
    let asked = std::cell::Cell::new(0);
    send_due_in(&d, BASE, Duration::from_secs(30), &taking(&asked));
    assert_eq!(asked.get(), 0);
    // a read that holds the case ends it
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    assert!(sender_due(&d, &hub_at(BASE), true, now()));
    let _ = fs::remove_dir_all(&d);
}

// (F20-8) A copy of the records that never saw a severity taken back does not bring the judgment back
// by a later event of another kind; a copy that saw both is taken.
#[test]
fn a_later_status_in_a_copy_that_missed_a_withdrawal_brings_nothing_back() {
    let d = temp("rc4");
    let (t1, t2, t3) = (
        "2026-12-16T09:00:00Z",
        "2026-12-16T10:00:00Z",
        "2026-12-16T11:00:00Z",
    );
    let event = |when: &str, status: &str| serde_json::json!({"when": when, "status": status, "by": "coordinator", "by_model": "deepseek-v4"});
    let major = claimed("F01-1", t1);
    // folder A takes the severity back
    let mut taken_back = major.clone();
    taken_back.as_object_mut().unwrap().remove("judged");
    let mut e = event(t2, "proposed");
    e["severity"] = "none".into();
    taken_back["history"].as_array_mut().unwrap().push(e);
    // folder B keeps the judgment and later only sets the status
    let mut wontfix = major.clone();
    wontfix["status"] = "wontfix".into();
    wontfix["history"]
        .as_array_mut()
        .unwrap()
        .push(event(t3, "wontfix"));
    let plan = |f: &Value| {
        let read = read::read_task(&folder(serde_json::json!([f]), &[]));
        plan_in(&d, &read, now()).unwrap();
    };
    plan(&major);
    assert_eq!(units(&d), Some(1));
    plan(&taken_back);
    assert_eq!(units(&d), None);
    plan(&wontfix);
    let s = state::peek(&d).unwrap().unwrap();
    let c = s.cases.values().next().unwrap();
    assert_eq!(
        units(&d),
        None,
        "the judgment taken back at {t2} came back from a copy that never saw it: {:?}",
        c.votes
            .iter()
            .map(|v| (v.rev, v.state.as_str()))
            .collect::<Vec<_>>()
    );
    // a copy that holds both events is taken (F22-5: told from a refusal - it judges the severity
    // anew, and the case counts again)
    let t4 = "2026-12-16T12:00:00Z";
    let mut both = major.clone();
    both["status"] = "wontfix".into();
    let mut none = event(t2, "proposed");
    none["severity"] = "none".into();
    let mut again = event(t4, "wontfix");
    again["severity"] = "major".into();
    let history = both["history"].as_array_mut().unwrap();
    history.extend([none, event(t3, "wontfix"), again]);
    plan(&both);
    assert_eq!(
        units(&d),
        Some(1),
        "a copy that saw every event was not taken"
    );
    let _ = fs::remove_dir_all(&d);
}

// (F22-2) A deletion asked for while a plan waits for the records' lock: the plan looks again under
// the lock, plans nothing and keeps nothing (the deletion takes the votes).
#[test]
fn a_plan_that_waited_for_the_lock_sees_a_deletion_asked_meanwhile() {
    let d = temp("planwaits");
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    let before = fs::read(state::state_path(&d)).unwrap();
    let held = state::lock(&d, Duration::ZERO).unwrap();
    let home = d.clone();
    let plan = std::thread::spawn(move || {
        let withdrawn = read("d1", "2026-12-16T10:00:00.000Z", Kind::NotCounted);
        plan_in(&home, &[withdrawn], now()).map(|_| ())
    });
    // the plan is past its first look and waits (2 s) for the lock
    std::thread::sleep(Duration::from_millis(400));
    fs::write(d.join(FORGET_OWED), "2026-12-16T10:00:01Z").unwrap();
    drop(held);
    let planned = plan.join().unwrap();
    assert!(planned.is_err(), "{planned:?}");
    assert_eq!(fs::read(state::state_path(&d)).unwrap(), before);
    assert!(owed_calls(&d).unwrap().is_empty());
    let _ = fs::remove_dir_all(&d);
}

// (F22-1) No state is saved without a salt: records bound before any plan (a GitHub confirmation) and
// put back later give a case the id it was sent with.
#[test]
fn records_bound_before_a_plan_keep_their_ids_when_put_back() {
    let d = temp("saltless");
    keyed(&d, BASE);
    let copy = fs::read(state::state_path(&d)).unwrap();
    let id = |d: &Path| {
        let s = state::peek(d).unwrap().unwrap();
        s.cases.values().next().unwrap().case.clone()
    };
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    let first = id(&d);
    fs::write(state::state_path(&d), copy).unwrap();
    plan_one(&d, "2026-12-16T09:00:00.000Z", Kind::Counted(outcome(&[1])));
    assert_eq!(id(&d), first);
    let _ = fs::remove_dir_all(&d);
}

// (F20-9) Records put back from an older copy give a case the id it was sent with.
#[test]
fn records_put_back_give_a_case_the_id_it_was_sent_with() {
    let d = sent_home("restored", BASE);
    let copy = fs::read(state::state_path(&d)).unwrap();
    let c = || {
        read(
            "d2",
            "2026-12-16T10:00:00.000Z",
            Kind::Counted(outcome(&[1])),
        )
    };
    plan_in(&d, &[c()], now()).unwrap();
    make_due(&d);
    let asked = std::cell::Cell::new(0);
    send_due_in(&d, BASE, Duration::from_secs(30), &taking(&asked));
    assert_eq!(asked.get(), 1);
    let first = state::peek(&d).unwrap().unwrap().cases["d2"].case.clone();
    fs::write(state::state_path(&d), &copy).unwrap();
    plan_in(&d, &[c()], now()).unwrap();
    let again = state::peek(&d).unwrap().unwrap().cases["d2"].case.clone();
    assert_eq!(again, first);
    let _ = fs::remove_dir_all(&d);
}

// (F20-2; K1) A deletion that cannot get the votes' sender lock does not begin: nothing is asked of
// the hub, the request stays recorded, so no vote is started after it.
#[test]
fn a_forget_while_a_vote_is_sent_does_not_begin() {
    let d = sent_home("sendheld", BASE);
    let _sending = lock_within(&d.join(SEND_LOCK), Duration::ZERO)
        .unwrap()
        .unwrap();
    let asked = std::cell::Cell::new(0);
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    assert!(matches!(&r, ForgetVotes::NotBegun(_, true)), "{r:?}");
    assert_eq!(asked.get(), 0);
    assert!(d.join(FORGET_OWED).is_file());
    assert!(state::peek(&d).unwrap().unwrap().forget.is_none());
    let line = r.line().0.unwrap();
    assert!(line.contains("no vote is started from now on"), "{line}");
    let _ = fs::remove_dir_all(&d);
}

// (F20-1; K1) The key that signs is the one in the file when both locks are got: a key put in its
// place while a vote was being sent is not taken for the records' own.
#[test]
fn the_key_that_signs_is_the_one_there_when_the_locks_are_got() {
    let d = sent_home("keyswap", BASE);
    let other = temp("otherkey");
    key::key_or_make(&other, BASE).unwrap();
    let sending = lock_within(&d.join(SEND_LOCK), Duration::ZERO)
        .unwrap()
        .unwrap();
    let (dd, oo) = (d.clone(), other.clone());
    let swapper = std::thread::spawn(move || {
        let t0 = Instant::now();
        while !dd.join(FORGET_OWED).is_file() && t0.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(5));
        }
        // the forget is on its way to the locks
        std::thread::sleep(Duration::from_millis(500));
        fs::copy(key::key_path(&oo), key::key_path(&dd)).unwrap();
        drop(sending);
    });
    let asked = std::cell::Cell::new(0);
    let r = forget_in(&d, &hub_at(BASE), &taking(&asked));
    swapper.join().unwrap();
    assert_eq!(asked.get(), 0, "{r:?}");
    assert!(
        matches!(&r, ForgetVotes::KeyLost(l) if l.contains("not the one these vote records were made with")),
        "{r:?}"
    );
    assert_eq!(state::aside_files(&d, key::OTHER_KEY_FILES).len(), 1);
    let _ = fs::remove_dir_all(&d);
    let _ = fs::remove_dir_all(&other);
}
