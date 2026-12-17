//! The votes' rules of `.collab/arena/stage2-contract.md` ("C3") against a state in a scratch
//! directory and an injected hub.

use std::cell::RefCell;
use std::path::PathBuf;

use super::plan::Kind;
use super::state::{Outcome, Player, REPLACED};
use super::*;

fn temp(tag: &str) -> PathBuf {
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
        kind,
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

fn answer(status: u16, body: &str) -> Answer {
    Answer {
        status: Some(status),
        body: body.into(),
        ..Default::default()
    }
}

fn hub_at(base: &str) -> Hub {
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

const BASE: &str = "http://127.0.0.1:9/T";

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
    let line = status_line(&d, true, None);
    assert!(line.starts_with("votes: 0 sent, 1 due (from "), "{line}");
    assert!(line.contains(", 0 waiting"), "{line}");
    // before the notice that names the votes was shown, the line says none is sent
    assert!(status_line(&d, false, None).contains("none is sent before the telemetry notice"));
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

// The sender waits for nothing: a flush that holds the sender lock, a deletion under way, a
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
        let _held = lock_within(&d.join(FLUSH_LOCK), Duration::ZERO)
            .unwrap()
            .unwrap();
        let r = send_due_in(&d, BASE, Duration::from_secs(30), &|b, t| hub.post(b, t));
        assert_eq!(r.skipped, "another flush is running");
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
    assert!(status_line(&d, true, None).contains("a deletion of the votes is pending"));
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
    key::key_or_make(&d).unwrap();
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
    assert!(!crate::telemetry::votes_notice_shown_in(&d));
    let first = crate::telemetry::first_run_notice_in(&d).unwrap();
    assert!(first.contains("arena votes"), "{first}");
    assert_eq!(fs::read_to_string(d.join("notice-shown")).unwrap(), "2");
    assert!(crate::telemetry::votes_notice_shown_in(&d));
    assert!(crate::telemetry::first_run_notice_in(&d).is_none());
    fs::write(d.join("notice-shown"), "1").unwrap();
    assert!(!crate::telemetry::votes_notice_shown_in(&d));
    let again = crate::telemetry::first_run_notice_in(&d).unwrap();
    assert!(
        again.starts_with("C3 telemetry now also sends arena votes"),
        "{again}"
    );
    assert!(again.lines().count() <= 3);
    assert!(crate::telemetry::votes_notice_shown_in(&d));
    assert!(crate::telemetry::first_run_notice_in(&d).is_none());
    let _ = fs::remove_dir_all(&d);
}

// The telemetry status names both files; the key's content never appears.
#[test]
fn the_status_names_the_files_and_never_the_key() {
    let d = temp("status");
    let lines = status_lines(&d).join("\n");
    assert!(lines.contains("arena key  : none yet"), "{lines}");
    assert!(lines.contains("arena votes: none yet"), "{lines}");
    let k = key::key_or_make(&d).unwrap();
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
    let lines = status_lines(&d).join("\n");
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
    key::key_or_make(&d).unwrap();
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
    let out = crate::telemetry::forget_at(&hub_at(&base), &d, &req, |_| true);
    let text = out.lines.join("\n");
    assert_eq!(out.exit, 3, "{text}");
    assert!(text.contains("are deleted at the hub first"), "{text}");
    assert!(
        text.contains("the arena key and the vote records are kept"),
        "{text}"
    );
    let sent: Value = serde_json::from_str(&bodies.try_recv().unwrap()).unwrap();
    assert_eq!(sent["payload"], FORGET_PAYLOAD);
    assert!(key::key_present(&d));
    assert!(state::peek(&d).unwrap().unwrap().forget.is_some());
    assert!(!d.join("salt").exists());
    let (base, _bodies) = loopback_hub(200, r#"{"ok":true,"deleted":{"cases":0}}"#);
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
    assert!(!sender_due(&d, true, now()));
    make_due(&d);
    assert!(sender_due(&d, true, now()));
    assert!(!sender_due(&d, false, now()));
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
    assert!(!sender_due(&d, true, now()));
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
    let k = key::key_or_make(&d).unwrap();
    let (base, bodies) = loopback_hub(200, r#"{"ok":true}"#);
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
    let (base, _bodies) = loopback_hub(503, r#"{"ok":false,"error":"database"}"#);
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
