//! The edge in scratch homes: the lock, the files, the sender's stops and bound, C5's fresh read, C4's
//! rounds, and a failure planted at every write, rename and removal (through the [`Disk`] layer). The
//! decisions themselves are the pure crate's vectors; the real binary is in
//! `crates/c3-cli/tests/arena_votes.rs`.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use c3_votes::{CaseMessage, Code, Limits, Name, Outcome, Payload, Token, VoterId};
use c3_votes_client::rows::{
    encode_key_file, encode_message_file, KeyFileName, KeyRef, RetireOp, RunContext, RunFacts, DAY,
    MAX_ROUNDS,
};
use c3_votes_client::{Key, KeyView};
use serde_json::{json, Value};

use crate::telemetry::lines::Said;

use super::test_hub::{asked, MemHub};
use super::*;

const INTAKE: &str = "http://127.0.0.1:9/T";
const OTHER: &str = "http://127.0.0.1:7/T";
const NOW: u64 = 1_800_000_000;

// ------------------------------------------------------------------------------------- helpers

/// A scratch telemetry home, removed at the end.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        let d = std::env::temp_dir().join(format!(
            "c3-votes-edge-{tag}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&d).unwrap();
        Scratch(d)
    }

    fn home(&self) -> Home {
        Home::at(&self.0)
    }

    /// A key file with the seed of `n`.
    fn put_key(&self, file: KeyFileName, n: u8, intake: &str) -> KeyRef {
        std::fs::write(
            self.0.join(file.file_name()),
            encode_key_file(&seed(n), intake).unwrap(),
        )
        .unwrap();
        KeyRef {
            voter: key(n).voter(),
            intake: intake.to_string(),
        }
    }

    /// A message file of the key of `n` as C3 writes it.
    fn put_message(&self, n: u8, m: &CaseMessage, due: u64, ok: bool) -> Name {
        let signed = key(n).sign(&Payload::Case(m.clone()));
        let dir = self.folder(n);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(c3_votes_client::rows::message_file_name(&signed.name, ok)),
            encode_message_file(due, &signed.body),
        )
        .unwrap();
        signed.name
    }

    fn folder(&self, n: u8) -> PathBuf {
        self.0.join("arena-msg").join(key(n).voter().to_hex())
    }

    /// Every file and empty folder below the home, with `/`.
    fn files(&self) -> BTreeSet<String> {
        fn walk(root: &Path, d: &Path, out: &mut BTreeSet<String>) {
            let mut empty = true;
            for e in std::fs::read_dir(d).unwrap().flatten() {
                empty = false;
                if e.file_type().unwrap().is_dir() {
                    walk(root, &e.path(), out);
                } else {
                    out.insert(rel(root, &e.path()));
                }
            }
            if empty && d != root {
                out.insert(format!("{}/", rel(root, d)));
            }
        }
        fn rel(root: &Path, p: &Path) -> String {
            p.strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        }
        let mut out = BTreeSet::new();
        walk(&self.0, &self.0, &mut out);
        out
    }

    /// [`Scratch::files`] without the two lock files.
    fn kept(&self) -> BTreeSet<String> {
        let mut f = self.files();
        f.remove("arena.key.lock");
        f.remove("arena-send.lock");
        f
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The test key number `n`.
fn seed(n: u8) -> [u8; 32] {
    [n; 32]
}

fn key(n: u8) -> Key {
    Key::from_seed(seed(n))
}

/// A case-form message of case `case` with the tokens `seen`.
fn message(case: u8, seen: &[u8]) -> CaseMessage {
    CaseMessage::snapshot(
        key(0).case_id(&format!("{case:064}")),
        1,
        seen.iter().map(|&t| token(t)).collect(),
        Outcome::EMPTY,
        &Limits::V2,
    )
    .unwrap()
}

fn token(t: u8) -> Token {
    key(0).token(&"0".repeat(64), &[t])
}

/// What a request was: the intake, the body, the time it was given.
type Posts = Arc<Mutex<Vec<(String, Vec<u8>, Duration)>>>;

/// Tools whose hub is `answer`; the random bytes are zeros (a new message is due at once), the clock
/// stands at [`NOW`].
fn tools(answer: impl Fn(&str, &[u8]) -> Reply + Send + Sync + 'static) -> (Tools, Posts) {
    let posts: Posts = Posts::default();
    let log = posts.clone();
    let mut t = Tools {
        post: Box::new(move |intake, body, left| {
            log.lock()
                .unwrap()
                .push((intake.to_string(), body.to_vec(), left));
            answer(intake, body)
        }),
        now: Box::new(|| NOW),
        random: Box::new(|b| {
            b.fill(0);
            Ok(())
        }),
        bound: Duration::from_secs(10),
        wait: Box::new(|_| ()),
        elapsed: Box::new(Duration::default),
    };
    clock(&mut t);
    (t, posts)
}

/// Gives the tools a clock that goes on by what is waited, and by what the test adds.
fn clock(t: &mut Tools) -> Arc<Mutex<Duration>> {
    let clock: Arc<Mutex<Duration>> = Arc::default();
    let (waited, read) = (clock.clone(), clock.clone());
    t.wait = Box::new(move |d| *waited.lock().unwrap() += d);
    t.elapsed = Box::new(move || *read.lock().unwrap());
    clock
}

/// Tools before the in-memory hub.
fn hub() -> (Tools, Posts, Arc<Mutex<MemHub>>) {
    let hub = Arc::new(Mutex::new(MemHub::default()));
    let h = hub.clone();
    let (t, posts) = tools(move |_, body| from_hub(&h.lock().unwrap().answer(body)));
    (t, posts, hub)
}

fn from_hub(a: &c3_votes::Answer) -> Reply {
    Reply {
        status: Some(a.status),
        body: a.body.clone(),
        retry_after: a.retry_after.map(|s| s.to_string().into_bytes()),
        why: String::new(),
    }
}

fn status(s: u16) -> Reply {
    Reply {
        status: Some(s),
        ..Default::default()
    }
}

fn no_answer() -> Reply {
    Reply {
        why: "a test".into(),
        ..Default::default()
    }
}

/// What C4 did and said.
#[derive(Debug)]
struct Out {
    done: bool,
    /// Whether something was deleted at the hub: then the backups there are named.
    deleted: bool,
    lines: Vec<String>,
}

/// C4, as `c3 arena --forget` runs it.
fn forget(home: &Home, tools: &Tools) -> Out {
    let mut said = Said::default();
    let done = super::forget(home, tools, &mut said);
    let lines = said.lines.clone();
    said.end();
    let hints = &said.lines[lines.len()..];
    // what is not finished is finished by the same command
    let again = "hint: c3 arena --forget asks again".to_string();
    assert_eq!(hints.contains(&again), !done, "{said:?}");
    Out {
        done,
        deleted: (hints.iter()).any(|h| h.starts_with("hint: the nightly backups there keep")),
        lines,
    }
}

/// Who signed a body, and whether it is a `forget`.
fn signer(body: &[u8]) -> (VoterId, bool) {
    let (voter, payload) = asked(body).expect("a body the hub takes");
    match payload {
        Payload::Case(_) => (voter, false),
        Payload::Forget => (voter, true),
        other => panic!("not one of the three forms: {other:?}"),
    }
}

/// A seed, in either case, or as the key file writes it, is in no text.
fn no_seed(text: &str, seeds: &[u8]) {
    let lower = text.to_ascii_lowercase();
    for &n in seeds {
        let hex = c3_votes::hex::encode(&seed(n));
        assert!(!lower.contains(&hex), "a seed in: {text}");
        assert!(!text.contains(&format!("{:?}", seed(n))), "{text}");
    }
}

// --------------------------------------------------------------------------- a second process

/// Not a test of its own: the second process of [`held_elsewhere`]. Without the variable it does
/// nothing.
#[test]
fn second_process_holds_a_lock() {
    use std::io::Read;
    let Some(path) = std::env::var_os("C3_VOTES_TEST_HOLD") else {
        return;
    };
    let _held = crate::telemetry::spool::lock_within(Path::new(&path), Duration::ZERO)
        .unwrap()
        .unwrap();
    println!("\nheld");
    let _ = io::stdin().read(&mut [0u8; 1]);
}

/// Run `then` while another process holds the lock file `path`.
fn held_elsewhere<T>(path: &Path, then: impl FnOnce() -> T) -> T {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "telemetry::votes::tests::second_process_holds_a_lock",
            "--nocapture",
        ])
        .env("C3_VOTES_TEST_HOLD", path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    while line.trim() != "held" {
        line.clear();
        assert_ne!(
            out.read_line(&mut line).unwrap(),
            0,
            "the second process ended without the lock"
        );
    }
    let r = then();
    drop(child.stdin.take());
    let mut rest = String::new();
    let _ = io::Read::read_to_string(&mut out, &mut rest);
    assert!(child.wait().unwrap().success());
    r
}

// ---------------------------------------------------------------------------------- the records

/// The records of one task: two reviewers on one brief, both with the mark of the key of `n`, and the
/// coordinator's decision on the first one's finding when `decided`.
fn write_task(root: &Path, task: &str, n: u8, decided: bool, more: &[&str]) {
    let reply = |i: i64, engine: &str, model: &str, verdict: &str, id: &str| {
        let consult = format!("c{i}");
        json!({
            "n": i, "consult_id": consult, "arena": key(n).mark(&consult),
            "purpose": "acceptance",
            "reviewer": { "provider": engine, "model": model, "engine": engine },
            "brief_sha256": "b1", "tree_sha256": "t1", "base_commit": "c1",
            "structured": true, "verdict": verdict, "finding_ids": [id],
            "bridge_outcome": "usable reply"
        })
    };
    let finding = |id: &str, i: i64, severity: &str, events: Vec<Value>| {
        json!({
            "id": id, "status": "proposed", "severity": severity, "locations": [],
            "claim": format!("claim {id}"), "evidence": [],
            "source": { "consult": i, "base_commit": "c1", "tree_sha256": "t1" },
            "history": events
        })
    };
    let mut history = vec![
        json!({ "when": "2026-12-16T10:00:00+01:00", "status": "proposed", "by": "codex-consult" }),
    ];
    if decided {
        history.push(
            json!({ "when": "2026-12-16T11:00:00+01:00", "status": "verified",
            "severity": "blocker", "by": "coordinator", "note": "ran it", "evidence": "repro" }),
        );
    }
    for note in more {
        history.push(
            json!({ "when": "2026-12-16T12:00:00+01:00", "status": "verified",
            "severity": "blocker", "by": "coordinator", "note": note, "evidence": "repro" }),
        );
    }
    let dir = root.join(task);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("sessions.json"),
        json!({ "codex": { "consults": [
            reply(1, "grok", "grok-4.7", "HOLD", "F1"),
            reply(2, "mcode", "MiniMax-M4", "ACCEPT", "F2"),
        ]}})
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        dir.join("findings.json"),
        json!({ "findings": [
            finding("F1", 1, "blocker", history),
            finding("F2", 2, "note", vec![json!({ "status": "proposed", "by": "codex-consult" })]),
        ]})
        .to_string(),
    )
    .unwrap();
}

fn tasks(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

// --------------------------------------------------------------------------- one whole life

// K2, K5, K6, K8, K9, K14, K16, K17, K21: key, mark, snapshot, case message, `.ok`, `forget`, nothing
// left but the two lock files - and the hub holds the snapshot the pure crate makes.
#[test]
fn a_life_from_the_first_key_to_the_forget() {
    let d = Scratch::new("life");
    let records = Scratch::new("life-records");
    let (t, posts, hub) = hub();
    let mut t = t;
    t.random = Box::new(|b| {
        b.fill(0);
        if b.len() == 32 {
            b.copy_from_slice(&seed(1));
        }
        Ok(())
    });
    let run = Run::with(true, INTAKE, d.home(), t);

    let (remembered, line) = run.start();
    assert_eq!(line, None);
    let k = remembered.clone().unwrap();
    assert_eq!(k.voter, key(1).voter());
    assert_eq!(
        std::fs::read(d.0.join("arena.key")).unwrap(),
        encode_key_file(&seed(1), INTAKE).unwrap()
    );
    assert_eq!(
        run.mark_for_entry(remembered.as_ref(), "c1"),
        (Some(key(1).mark("c1")), None)
    );
    assert_eq!(d.kept(), BTreeSet::from(["arena.key".to_string()]));

    write_task(&records.0, "t", 1, true, &[]);
    assert_eq!(run.after_records(&records.0, &tasks(&["t", "gone"])), None);
    let queued = d.home().messages_of(&k.voter).unwrap();
    assert_eq!(queued.len(), 1);
    assert_eq!((queued[0].ok, queued[0].due), (false, NOW));
    // the same records again: nothing new (K9)
    let before = d.files();
    assert_eq!(run.after_records(&records.0, &tasks(&["t"])), None);
    assert_eq!(d.files(), before);

    let said = run.sender().unwrap();
    assert_eq!(
        said,
        format!(
            "arena votes: {} at {INTAKE}: HTTP 200, confirmed; renamed to .ok",
            queued[0].name.to_hex()
        )
    );
    let acknowledged = d.home().messages_of(&k.voter).unwrap();
    assert_eq!(acknowledged.len(), 1);
    assert!(acknowledged[0].ok);
    assert_eq!(acknowledged[0].body, queued[0].body, "unchanged bytes");
    {
        let hub = hub.lock().unwrap();
        let stored: Vec<_> = hub.cases_of(&k.voter).collect();
        assert_eq!(stored.len(), 1);
        let alone = c3_votes::merge_message(None, &queued[0].message, &Limits::V2);
        assert_eq!(stored[0].state, alone, "the hub's case is the snapshot");
    }
    // sent: nothing is made or asked again
    assert_eq!(run.end(&records.0, &tasks(&["t"])), None);
    assert_eq!(posts.lock().unwrap().len(), 1);

    // a further decision: a new snapshot with more tokens; the older `.ok` goes (prune, K6)
    write_task(&records.0, "t", 1, true, &["again"]);
    let said = run.end(&records.0, &tasks(&["t"]));
    let now = d.home().messages_of(&k.voter).unwrap();
    assert_eq!(now.len(), 1, "{:?}", d.files());
    assert_ne!(now[0].name, acknowledged[0].name);
    assert_eq!(
        said,
        Some(format!(
            "arena votes: {} at {INTAKE}: HTTP 200, confirmed; renamed to .ok",
            now[0].name.to_hex()
        ))
    );

    let shown = sent(&d.home(), INTAKE).join("\n");
    assert!(
        shown.contains(&String::from_utf8(now[0].body.clone()).unwrap()),
        "{shown}"
    );

    let (t, _) = {
        let h = hub.clone();
        tools(move |_, body| from_hub(&h.lock().unwrap().answer(body)))
    };
    let out = forget(&d.home(), &t);
    assert!(out.done && out.deleted, "{out:?}");
    assert_eq!(
        out.lines,
        [format!(
            "arena votes: forget {} at {INTAKE}: HTTP 200, confirmed, 1 case(s) deleted; this run removed the key and its messages here",
            key(1).sign(&Payload::Forget).name.to_hex()
        )]
    );
    assert!(d.kept().iter().all(|f| f == "arena-msg/"), "{:?}", d.kept());
    let hub = hub.lock().unwrap();
    assert_eq!(hub.cases.len(), 0);
    let kinds: Vec<_> = hub.bodies.iter().map(|b| signer(b)).collect();
    let v = k.voter;
    assert_eq!(kinds, [(v, false), (v, false), (v, true)]);
    no_seed(
        &format!("{said:?}{shown}{out:?}{:?}", d.home().read_keys()),
        &[1],
    );
}

// K23: a run that is not allowed makes and sends nothing, whatever the files hold.
#[test]
fn a_run_not_allowed_changes_nothing() {
    let d = Scratch::new("off");
    let records = Scratch::new("off-records");
    let k = d.put_key(KeyFileName::Active, 1, INTAKE);
    d.put_message(1, &message(1, &[1]), 0, false);
    write_task(&records.0, "t", 1, true, &[]);
    let before = d.files();
    let (t, posts) = tools(|_, _| panic!("nothing may be sent"));
    let run = Run::with(false, INTAKE, d.home(), t);
    assert_eq!(run.start(), (None, None));
    assert_eq!(run.mark_for_entry(Some(&k), "c1"), (None, None));
    assert_eq!(run.end(&records.0, &tasks(&["t"])), None);
    assert_eq!(d.files(), before);
    assert!(posts.lock().unwrap().is_empty());
    // and a member is not allowed where the panel's run was not
    let (t, _) = tools(|_, _| no_answer());
    assert!(!Run::with(true, INTAKE, d.home(), t).and(false).allowed());
}

// K8: the mark is the remembered key's, and only while it is the active one.
#[test]
fn no_mark_once_the_remembered_key_is_not_the_active_one() {
    let d = Scratch::new("mark");
    let k = d.put_key(KeyFileName::Active, 1, INTAKE);
    let (t, _) = tools(|_, _| no_answer());
    let run = Run::with(true, INTAKE, d.home(), t);
    assert_eq!(run.start(), (Some(k.clone()), None));
    assert_eq!(
        run.mark_for_entry(Some(&k), "x"),
        (Some(key(1).mark("x")), None)
    );
    d.put_key(KeyFileName::Active, 2, INTAKE);
    assert_eq!(run.mark_for_entry(Some(&k), "x"), (None, None));
    d.put_key(KeyFileName::Active, 1, INTAKE);
    assert_eq!(d.home().retire(&k).0, RetireOp::Rename);
    assert_eq!(run.mark_for_entry(Some(&k), "x"), (None, None));
    // and no key is made while one is being deleted
    assert_eq!(run.start(), (None, None));
    assert!(!d.0.join("arena.key").exists());
    // a key for another intake is not this run's (C1): no mark, nothing made or sent
    let d = Scratch::new("mark-other");
    d.put_key(KeyFileName::Active, 1, OTHER);
    d.put_message(1, &message(1, &[1]), 0, false);
    let before = d.kept();
    let records = Scratch::new("mark-records");
    write_task(&records.0, "t", 1, true, &[]);
    let (t, posts) = tools(|_, _| no_answer());
    let run = Run::with(true, INTAKE, d.home(), t);
    assert_eq!(run.start(), (None, None));
    assert_eq!(run.end(&records.0, &tasks(&["t"])), None);
    assert_eq!(d.kept(), before);
    assert!(posts.lock().unwrap().is_empty());
}

// ------------------------------------------------------------------------------------ the lock

// K3, E1: another process holds `arena.key.lock` - every step that needs the key state is a failed one
// that says so and changes nothing, C4 too.
#[test]
fn a_read_without_the_lock_is_a_failed_step() {
    let d = Scratch::new("lock");
    let records = Scratch::new("lock-records");
    let k = d.put_key(KeyFileName::Active, 1, INTAKE);
    d.put_message(1, &message(1, &[1]), 0, false);
    write_task(&records.0, "t", 1, true, &[]);
    let before = d.kept();
    let lock = d.0.join("arena.key.lock");
    held_elsewhere(&lock, || {
        std::thread::scope(|s| {
            let (home, records, k) = (&d, &records, &k);
            let run = || {
                let (t, posts) = tools(|_, _| panic!("nothing may be sent"));
                (Run::with(true, INTAKE, home.home(), t), posts)
            };
            s.spawn(move || {
                let t0 = Instant::now();
                assert_eq!(home.home().read_keys().view, KeyView::Failed);
                assert!(t0.elapsed() >= Duration::from_secs(2), "it waits 2 s");
            });
            s.spawn(move || {
                let (key, line) = run().0.start();
                assert_eq!(key, None);
                assert!(line.unwrap().contains("arena.key.lock"));
            });
            s.spawn(move || {
                let (mark, line) = run().0.mark_for_entry(Some(k), "c1");
                assert_eq!(mark, None);
                assert!(line.unwrap().contains("arena.key.lock"));
            });
            s.spawn(move || {
                let line = run().0.after_records(&records.0, &tasks(&["t"])).unwrap();
                assert!(line.contains("arena.key.lock"), "{line}");
            });
            s.spawn(move || {
                let line = run().0.sender().unwrap();
                assert!(
                    line.starts_with("arena votes: nothing was sent: "),
                    "{line}"
                );
                assert!(line.contains("arena.key.lock"), "{line}");
            });
            s.spawn(move || {
                let (op, why) = home.home().retire(k);
                assert_eq!(op, RetireOp::Failed);
                assert!(why.contains("arena.key.lock"), "{why}");
                let (path, _) = home.home().drop_key(k).unwrap_err();
                assert!(path.ends_with("arena.key.lock"), "{path:?}");
            });
            s.spawn(move || {
                let (t, posts) = tools(|_, _| panic!("nothing may be sent"));
                let out = forget(&home.home(), &t);
                assert!(!out.done && !out.deleted, "{out:?}");
                assert!(out.lines[0].contains("arena.key.lock"), "{out:?}");
                assert!(posts.lock().unwrap().is_empty());
            });
        });
    });
    assert_eq!(d.kept(), before);
    // the holder is gone: the same steps go through
    assert_eq!(d.home().read_keys().view, KeyView::Active(k));
}

// K3: the lock is free while a request is under way.
#[test]
fn the_key_lock_is_not_held_across_a_request() {
    let d = Scratch::new("across");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    d.put_message(1, &message(1, &[1]), 0, false);
    let dir = d.0.clone();
    let free = move || {
        crate::telemetry::spool::lock_within(&dir.join("arena.key.lock"), Duration::ZERO)
            .unwrap()
            .is_some()
    };
    let (t, posts) = tools(move |_, _| {
        assert!(free(), "held across a request");
        status(410)
    });
    let run = Run::with(true, INTAKE, d.home(), t);
    run.sender().unwrap();
    assert_eq!(posts.lock().unwrap().len(), 2, "a case, then the forget");
}

// K13, R13: a second sender does nothing, at once and without a word.
#[test]
fn a_second_sender_does_nothing() {
    let d = Scratch::new("second");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    d.put_message(1, &message(1, &[1]), 0, false);
    let (t, posts) = tools(|_, _| no_answer());
    let run = Run::with(true, INTAKE, d.home(), t);
    held_elsewhere(&d.0.join("arena-send.lock"), || {
        let t0 = Instant::now();
        assert_eq!(run.sender(), None);
        assert!(t0.elapsed() < Duration::from_secs(1), "{:?}", t0.elapsed());
    });
    assert!(posts.lock().unwrap().is_empty());
    assert!(run.sender().is_some(), "the lock is free again");
    assert_eq!(posts.lock().unwrap().len(), 1);
}

// K13: a lock that cannot be taken for another reason than a second sender: nothing is sent, and that
// is said.
#[test]
fn a_sender_lock_that_cannot_be_opened_is_said() {
    let d = Scratch::new("sendlock");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    d.put_message(1, &message(1, &[1]), 0, false);
    std::fs::create_dir(d.0.join("arena-send.lock")).unwrap();
    let (t, posts) = tools(|_, _| no_answer());
    let line = Run::with(true, INTAKE, d.home(), t).sender().unwrap();
    assert!(
        line.starts_with("arena votes: nothing was sent: the lock was not got ("),
        "{line}"
    );
    assert!(line.contains("arena-send.lock"), "{line}");
    assert!(posts.lock().unwrap().is_empty());
}

// ------------------------------------------------------------------------- files that hold no key

// K2, K16, K20, R12: garbage, an empty file, one that cannot be read, under either name: a failed
// step that names the file; nothing is made, sent or changed, and C4 ends nonzero.
#[test]
fn a_key_file_that_holds_no_key_stops_every_step_and_is_named() {
    let d = Scratch::new("nokey");
    for file in [KeyFileName::Active, KeyFileName::Retiring] {
        for bad in [Some("not a key\n"), Some(""), None] {
            let path = d.0.join(file.file_name());
            match bad {
                Some(t) => std::fs::write(&path, t).unwrap(),
                // a folder in its place: there, and no read of it goes through
                None => std::fs::create_dir(&path).unwrap(),
            }
            // a good key under the other name does not help a bad retiring file
            if file == KeyFileName::Retiring {
                d.put_key(KeyFileName::Active, 1, INTAKE);
            }
            d.put_message(1, &message(1, &[1]), 0, false);
            let before = d.kept();
            let name = path.display().to_string();
            let (t, posts) = tools(|_, _| panic!("nothing may be sent"));
            let run = Run::with(true, INTAKE, d.home(), t);
            let (remembered, line) = run.start();
            assert_eq!(remembered, None);
            assert!(line.unwrap().contains(&name));
            let said = run.sender().unwrap();
            assert!(said.contains(&name), "{said}");
            // both steps of a run's end meet it: a clause of each, in one line
            let said = run.end(&d.0, &tasks(&["t"])).unwrap();
            assert_eq!(said.matches("no snapshot was made (").count(), 1, "{said}");
            assert_eq!(said.matches("nothing was sent: ").count(), 1, "{said}");
            assert!(key_trouble(&d.home(), INTAKE).unwrap().contains(&name));
            assert!(sent(&d.home(), INTAKE)[0].contains(&name));
            assert!(key_here(&d.home()));
            let out = forget(&d.home(), &run_tools(&posts));
            assert!(!out.done && !out.deleted, "{out:?}");
            assert!(out.lines[0].contains(&name), "{out:?}");
            let why = "arena votes: this step asked no forget: the key could not be read (";
            assert!(out.lines[0].starts_with(why), "{out:?}");
            assert_eq!(d.kept(), before);
            assert!(posts.lock().unwrap().is_empty());
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::remove_dir(&path);
        }
    }
}

/// Tools that may send nothing, writing what they send into `posts`.
fn run_tools(posts: &Posts) -> Tools {
    let log = posts.clone();
    let (mut t, _) = tools(|_, _| no_answer());
    t.post = Box::new(move |i, b, l| {
        log.lock().unwrap().push((i.into(), b.to_vec(), l));
        no_answer()
    });
    t
}

// K2, R31 (F39-3): a key file that is too long to be read whole holds no key, whatever it begins with.
#[test]
fn a_key_file_that_is_too_long_holds_no_key() {
    let d = Scratch::new("long-key");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let path = d.0.join("arena.key");
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.resize(1 << 20, b' ');
    bytes.push(0xff);
    std::fs::write(&path, bytes).unwrap();
    let (t, posts) = tools(|_, _| panic!("nothing may be sent"));
    let run = Run::with(true, INTAKE, d.home(), t);
    let (k, line) = run.start();
    assert!(k.is_none() && line.unwrap().contains("arena.key"));
    assert!(run.sender().unwrap().contains("nothing was sent"));
    let (t, _) = tools(|_, _| panic!("nothing may be sent"));
    let out = forget(&d.home(), &t);
    assert!(!out.done && path.exists(), "{out:?}");
    assert!(posts.lock().unwrap().is_empty());
}

// K5: a message file that is too long holds no message, and the sender removes it like any other such file.
#[test]
fn a_message_file_that_is_too_long_goes() {
    let d = Scratch::new("long-message");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let name = d
        .put_message(1, &message(1, &[1]), NOW + 1000, false)
        .to_hex();
    let other = d
        .put_message(1, &message(2, &[1]), NOW + 1000, false)
        .to_hex();
    let path = d.folder(1).join(&name);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.resize((1 << 20) + 1, b' ');
    std::fs::write(&path, bytes).unwrap();
    let (t, _) = tools(|_, _| panic!("nothing is due"));
    Run::with(true, INTAKE, d.home(), t).sender();
    assert!(!path.exists());
    assert!(d.folder(1).join(&other).exists());
}

// K13, R46: a refusal whose new due time could not be written is not said to wait a day: what was
// done to its file is said.
#[test]
fn a_refusal_that_was_not_noted_is_not_put_off() {
    use crate::telemetry::spool::lock_within;
    for held in [false, true] {
        let d = Scratch::new("refusal-unnoted");
        let k = d.put_key(KeyFileName::Active, 1, INTAKE);
        d.put_message(1, &message(1, &[1]), 0, false);
        let path = d.0.join("arena.key.lock");
        let (mut t, _) = tools(move |_, _| {
            if held {
                let lock = lock_within(&path, Duration::ZERO).unwrap().unwrap();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(1800));
                    drop(lock);
                });
            }
            status(413)
        });
        t.bound = Duration::from_secs(1);
        let said = Run::with(true, INTAKE, d.home(), t).sender().unwrap();
        assert!(said.contains("HTTP 413, not confirmed; "), "{said}");
        assert_eq!(said.contains("the lock was not got ("), held, "{said}");
        assert_eq!(said.contains("due set to "), !held, "{said}");
        let due = d.home().messages_of(&k.voter).unwrap()[0].due;
        assert_eq!(due == 0, held, "{due} {said}");
        std::thread::sleep(Duration::from_millis(if held { 1200 } else { 0 }));
    }
}

// K13, K15: messages whose files are gone when their refusals come are neither put off nor kept; each
// answer is named.
#[test]
fn a_refusal_of_a_message_that_is_gone_is_said_and_not_put_off() {
    let d = Scratch::new("refusal-gone");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    for seen in 1..=3 {
        d.put_message(1, &message(1, &[seen]), 0, false);
    }
    let folder = d.folder(1);
    let answers = std::sync::Mutex::new(vec![413, 403, 413]);
    let (t, posts) = tools(move |_, _| {
        let _ = std::fs::remove_dir_all(&folder);
        status(answers.lock().unwrap().pop().unwrap())
    });
    let said = Run::with(true, INTAKE, d.home(), t).sender();
    assert_eq!(posts.lock().unwrap().len(), 3);
    let said = said.expect("what the hub answered is said");
    // R45: one clause per answer
    assert_eq!(said.matches("; its file was gone").count(), 3, "{said}");
    assert_eq!(said.matches("HTTP 413").count(), 2, "{said}");
    assert!(said.contains("HTTP 403"), "{said}");
    assert!(!said.contains("due set to"), "{said}");
}

// K19, R45 (F06-6): what a `410` did is said in its own clause, not as the reason why an earlier
// message waits; the refusal keeps its clause.
#[test]
fn a_410_is_no_reason_of_an_earlier_refusal() {
    let d = Scratch::new("refusal-then-410");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    for seen in 1..=2 {
        d.put_message(1, &message(1, &[seen]), 0, false);
    }
    let answers = std::sync::Mutex::new(vec![410, 413]);
    let (t, _) = tools(move |_, _| status(answers.lock().unwrap().pop().unwrap_or(500)));
    let said = Run::with(true, INTAKE, d.home(), t).sender().unwrap();
    let refused = said
        .find("HTTP 413, not confirmed; due set to ")
        .expect(&said);
    let gone = said
        .find("HTTP 410, not confirmed; left: a message, .ok absent; the key that signed it was retired here; ")
        .expect(&said);
    let deletion = said.find("; forget ").expect(&said);
    assert!(refused < gone && gone < deletion, "{said}");
}

// K20 (F19-4 of votes-b-delta), R45: each answer has its own clause.
#[test]
fn a_refused_and_a_kept_message_have_their_own_reasons() {
    let d = Scratch::new("two-reasons");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    for seen in 1..=2 {
        d.put_message(1, &message(1, &[seen]), 0, false);
    }
    let answers = std::sync::Mutex::new(vec![503, 413]);
    let (t, _) = tools(move |_, _| status(answers.lock().unwrap().pop().unwrap()));
    let said = Run::with(true, INTAKE, d.home(), t).sender().unwrap();
    assert!(
        said.contains("HTTP 413, not confirmed; due set to "),
        "{said}"
    );
    assert!(
        said.contains("HTTP 503, not confirmed; left: a message, .ok absent"),
        "{said}"
    );
}

// K13: a queued file beside its `.ok` that cannot be removed after the answer is still here.
#[test]
fn a_leftover_that_cannot_be_removed_is_still_here() {
    let d = Scratch::new("leftover-stays");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let name = d.put_message(1, &message(1, &[1]), 0, false).to_hex();
    let queued = d.folder(1).join(&name);
    let ok = d.folder(1).join(format!("{name}.ok"));
    let (home, armed) = failing(&d, Op::RemoveFile, When::Before);
    let from = queued.clone();
    let (t, _) = tools(move |_, _| {
        std::fs::copy(&from, &ok).unwrap();
        status(413)
    });
    let said = Run::with(true, INTAKE, home, t).sender().unwrap();
    assert!(!*armed.lock().unwrap() && queued.exists());
    let act = "; the queued copy removed failed (planted)";
    assert!(said.contains(act), "{said}");
}

// K20: an intake that is refused has no name to show.
#[test]
fn a_refused_intake_is_said_as_one() {
    let d = Scratch::new("refused-intake");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    d.put_message(1, &message(1, &[1]), NOW, false);
    let shown = sent(&d.home(), "").join("\n");
    assert!(
        shown.contains("queued; the intake C3 is set to is refused"),
        "{shown}"
    );
    assert!(!shown.contains("names another intake"), "{shown}");
    for text in [shown, status_line(&d.home(), "")] {
        assert!(
            text.contains("the intake C3 is set to is refused, and a run with that setting marks and sends no vote"),
            "{text}"
        );
    }
}

// K20 (F39-12, F39-14): both key files there: the messages of the active one wait, their key is here.
#[test]
fn both_key_files_there_and_the_active_ones_messages_wait() {
    let d = Scratch::new("both-shown");
    d.put_key(KeyFileName::Active, 2, INTAKE);
    d.put_key(KeyFileName::Retiring, 1, INTAKE);
    d.put_message(2, &message(1, &[1]), NOW, false);
    let shown = sent(&d.home(), INTAKE).join("\n");
    assert!(
        shown.contains("queued; the key of other votes is kept here to delete them"),
        "{shown}"
    );
    assert!(!shown.contains("its key is not here"), "{shown}");
}

// K20, note e: the key is gone, its messages are not - the sender removes the folders, says it, and
// makes no request; before that `c3 arena` says so on its own.
#[test]
fn without_a_key_the_messages_go_and_nothing_is_sent() {
    let d = Scratch::new("lost");
    d.put_message(1, &message(1, &[1]), 0, false);
    d.put_message(2, &message(1, &[1]), 0, true);
    assert_eq!(
        key_trouble(&d.home(), INTAKE).unwrap(),
        "arena votes: 1 queued, 1 acknowledged by the hub (no key here, and a run that finds none sends none of them; what a lost key sent stays at the hub as it is: C3 cannot delete it), as read just now, without the lock"
    );
    assert!(!key_here(&d.home()));
    let (t, posts) = tools(|_, _| panic!("nothing may be sent"));
    let said = Run::with(true, INTAKE, d.home(), t).sender().unwrap();
    assert!(
        said.contains("the messages of a lost key were removed"),
        "{said}"
    );
    assert!(!said.contains("stays at the hub"), "{said}");
    assert!(d.kept().iter().all(|f| f == "arena-msg/"), "{:?}", d.kept());
    assert!(posts.lock().unwrap().is_empty());
    assert_eq!(key_trouble(&d.home(), INTAKE), None);
    let (t, _) = tools(|_, _| panic!("nothing may be sent"));
    let out = forget(&d.home(), &t);
    assert!(out.done && !out.deleted, "{out:?}");
    assert!(out.lines[0].contains("there is no key here"), "{out:?}");
    assert_eq!(out.lines.len(), 1, "{out:?}");
    assert!(!d.0.join("arena.key").exists());
    // what a lost key left here is named by the command that cannot delete it
    d.put_message(1, &message(1, &[1]), 0, false);
    let out = forget(&d.home(), &t);
    assert!(out.done && !out.deleted, "{out:?}");
    assert!(
        out.lines[1].starts_with("arena votes: 1 file(s) under "),
        "{out:?}"
    );
}

// K13: a key that names another intake than the one C3 is set to: nothing is sent, and `c3 arena` and
// `--sent` say why.
#[test]
fn a_key_of_another_intake_is_said() {
    let d = Scratch::new("elsewhere");
    d.put_key(KeyFileName::Active, 1, OTHER);
    d.put_message(1, &message(1, &[1]), 0, false);
    let (t, posts) = tools(|_, _| no_answer());
    assert_eq!(Run::with(true, INTAKE, d.home(), t).sender(), None);
    assert!(posts.lock().unwrap().is_empty());
    let why = format!("C3 is set to {INTAKE} now, and a run with that setting marks and sends no vote with this key");
    assert!(key_trouble(&d.home(), INTAKE).unwrap().contains(&why));
    let shown = sent(&d.home(), INTAKE).join("\n");
    assert!(shown.contains(&why), "{shown}");
    assert!(
        shown.contains("queued; its key names another intake"),
        "{shown}"
    );
    assert_eq!(key_trouble(&d.home(), OTHER), None);
}

// K9: a folder of tasks that cannot be read is said, one that is not there is not.
#[test]
fn a_folder_of_tasks_that_cannot_be_read_is_said() {
    let d = Scratch::new("noroot");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let (t, _) = tools(|_, _| no_answer());
    let run = Run::with(true, INTAKE, d.home(), t);
    let gone = d.0.join("not-there");
    assert_eq!(run.after_records(&gone, &tasks(&["t"])), None);
    let file = d.0.join("a-file");
    std::fs::write(&file, "x").unwrap();
    let line = run.after_records(&file, &tasks(&["t"])).unwrap();
    assert!(line.contains('t'), "{line}");
}

// --------------------------------------------------------------------------- the message files

// K5, K6, E10, R27, R33: an active key's sender removes the other voters' folders, files that are no
// message, and a queued `<name>` beside its `.ok`; a file it cannot read stays, and so does what is
// no folder. Nothing of them is sent.
#[test]
fn the_sender_cleans_up_before_it_sends() {
    let d = Scratch::new("clean");
    let k = d.put_key(KeyFileName::Active, 1, INTAKE);
    let mine = d.folder(1);
    let pair = d.put_message(1, &message(1, &[1]), 0, false);
    d.put_message(1, &message(1, &[1]), 0, true);
    let good = d.put_message(1, &message(2, &[1]), NOW + 5, false);
    d.put_message(2, &message(3, &[1]), 0, false);
    std::fs::create_dir_all(d.0.join("arena-msg").join("notes")).unwrap();
    std::fs::write(d.0.join("arena-msg").join("readme.txt"), "x").unwrap();
    // no messages: a name of no form, garbage under a good name, another message's bytes, a name that
    // is not its payload's, the key of another voter, a file left beside by a killed write
    std::fs::write(mine.join("readme.txt"), "x").unwrap();
    std::fs::write(mine.join("0".repeat(64)), "0\n{}\n").unwrap();
    let bytes = std::fs::read(mine.join(good.to_hex())).unwrap();
    std::fs::write(mine.join("1".repeat(64)), &bytes).unwrap();
    std::fs::write(mine.join(format!(".{}.0.tmp", good.to_hex())), &bytes).unwrap();
    let foreign = key(2).sign(&Payload::Case(message(4, &[1])));
    std::fs::write(
        mine.join(foreign.name.to_hex()),
        encode_message_file(0, &foreign.body),
    )
    .unwrap();
    // there, and it cannot be read
    std::fs::create_dir(mine.join("2".repeat(64))).unwrap();

    let (t, posts) = tools(|_, _| panic!("nothing here is due"));
    let run = Run::with(true, INTAKE, d.home(), t);
    let unread = "arena votes: 1 message file(s) could not be read and were left";
    assert_eq!(run.sender().as_deref(), Some(unread));
    let v = k.voter.to_hex();
    assert_eq!(
        d.kept(),
        BTreeSet::from([
            "arena.key".to_string(),
            "arena-msg/readme.txt".to_string(),
            format!("arena-msg/{v}/{}.ok", pair.to_hex()),
            format!("arena-msg/{v}/{}", good.to_hex()),
            format!("arena-msg/{v}/{}/", "2".repeat(64)),
        ])
    );
    assert!(posts.lock().unwrap().is_empty());
}

// The sender reads what it may send or remove: an acknowledged file with no queued one beside it is
// taken by its name, so what it holds is never read (a folder gains one per decided case).
#[test]
fn a_lone_acknowledged_file_is_not_read() {
    let d = Scratch::new("lone-ok");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let lone = format!("{}.ok", "3".repeat(64));
    std::fs::create_dir_all(d.folder(1)).unwrap();
    std::fs::write(d.folder(1).join(&lone), "not a message").unwrap();
    let (t, posts) = tools(|_, _| panic!("nothing here is due"));
    let run = Run::with(true, INTAKE, d.home(), t);
    assert_eq!(run.sender().as_deref(), None);
    assert!(d.folder(1).join(&lone).exists());
    assert!(posts.lock().unwrap().is_empty());
}

// K6: what C2 removes when it writes - acknowledged snapshots of the same case the new one stands for.
#[test]
fn prune_removes_acknowledged_subsets_alone() {
    let d = Scratch::new("prune");
    let subset = d.put_message(1, &message(1, &[1]), 0, true);
    let queued = d.put_message(1, &message(1, &[2]), 0, false);
    let not_subset = d.put_message(1, &message(1, &[1, 9]), 0, true);
    let other_case = d.put_message(1, &message(2, &[1]), 0, true);
    let new = message(1, &[1, 2, 3]);
    let name = d.put_message(1, &new, 0, false);
    d.home().prune(&key(1).voter(), &new).unwrap();
    let left: BTreeSet<Name> = d
        .home()
        .messages_of(&key(1).voter())
        .unwrap()
        .into_iter()
        .map(|m| m.name)
        .collect();
    assert_eq!(left, BTreeSet::from([queued, not_subset, other_case, name]));
    assert!(!left.contains(&subset));
}

// R14, R26: due within a day of the writing; sent from the due second on; more than two days ahead is
// a clock that was set back, and due.
#[test]
fn a_message_is_sent_when_it_is_due() {
    for (due, goes) in [
        (NOW - 1, true),
        (NOW, true),
        (NOW + 1, false),
        (NOW + 2 * DAY, false),
        (NOW + 2 * DAY + 1, true),
    ] {
        let d = Scratch::new("due");
        d.put_key(KeyFileName::Active, 1, INTAKE);
        d.put_message(1, &message(1, &[1]), due, false);
        let (t, posts, _) = hub();
        Run::with(true, INTAKE, d.home(), t).sender();
        assert_eq!(posts.lock().unwrap().len(), usize::from(goes), "due {due}");
    }
    for random in [0u64, 1, DAY - 1, DAY, u64::MAX] {
        let d = Scratch::new("due-new");
        let records = Scratch::new("due-records");
        let k = d.put_key(KeyFileName::Active, 1, INTAKE);
        write_task(&records.0, "t", 1, true, &[]);
        let (mut t, _) = tools(|_, _| no_answer());
        t.random = Box::new(move |b| {
            b.copy_from_slice(&random.to_be_bytes());
            Ok(())
        });
        let run = Run::with(true, INTAKE, d.home(), t);
        assert_eq!(run.after_records(&records.0, &tasks(&["t"])), None);
        let due = d.home().messages_of(&k.voter).unwrap()[0].due;
        assert!((NOW..NOW + DAY).contains(&due), "{random}: {due}");
    }
}

// K9, R36, §1: the folder's own spelling names the task; records that do not read are said and stop
// nothing; only a case that is mine, contested and decided makes a message.
#[test]
fn snapshots_are_made_of_what_the_records_hold() {
    let d = Scratch::new("records");
    let r = Scratch::new("records-root");
    let k = d.put_key(KeyFileName::Active, 1, INTAKE);
    write_task(&r.0, "Task-A", 1, true, &[]);
    write_task(&r.0, "undecided", 1, false, &[]);
    write_task(&r.0, "foreign", 2, true, &[]);
    write_task(&r.0, "broken", 1, true, &[]);
    std::fs::write(r.0.join("broken").join("findings.json"), "{").unwrap();
    write_task(&r.0, "unread", 1, true, &[]);
    std::fs::write(
        r.0.join("unread").join("findings.json"),
        r#"{"findings": 7}"#,
    )
    .unwrap();
    let (t, _) = tools(|_, _| no_answer());
    let run = Run::with(true, INTAKE, d.home(), t);
    let typed = ["Task-A", "undecided", "foreign", "broken", "unread"];
    assert_eq!(
        run.after_records(&r.0, &tasks(&typed)).unwrap(),
        "arena votes: the records of broken, unread could not be read"
    );
    let made = d.home().messages_of(&k.voter).unwrap();
    assert_eq!(made.len(), 1, "Task-A alone");
    // typed in another case where the file system ignores case: the same case id, so nothing new
    if r.0.join("task-a").is_dir() {
        assert_eq!(run.after_records(&r.0, &tasks(&["task-a"])), None);
        assert_eq!(d.home().messages_of(&k.voter).unwrap(), made);
    }
}

// ------------------------------------------------------------------------- the answers, the stops

// K13, K15, R13: the sender stops at the first no-answer, 503 or 429; another answer does not stop it.
#[test]
fn the_sender_stops_at_no_answer_503_and_429() {
    let after = |s: &str| Reply {
        status: Some(429),
        retry_after: Some(s.as_bytes().to_vec()),
        ..Default::default()
    };
    let cases: Vec<(&str, Reply, usize, u64)> = vec![
        // what is answered, the requests of three due messages, the due time of the first afterwards
        ("no answer", no_answer(), 1, 10),
        ("503", status(503), 1, 10),
        ("429", after("120"), 1, NOW + 120),
        ("429, no number", after("soon"), 1, NOW + 3600),
        ("500", status(500), 3, 10),
        ("200 that confirms nothing", status(200), 3, 10),
        ("307", status(307), 3, 10),
        ("400", status(400), 3, NOW + DAY),
        ("401", status(401), 3, NOW + DAY),
        ("403", status(403), 3, NOW + DAY),
        ("413", status(413), 3, NOW + DAY),
    ];
    for (what, reply, requests, due) in cases {
        let d = Scratch::new("stops");
        let k = d.put_key(KeyFileName::Active, 1, INTAKE);
        let first = d.put_message(1, &message(1, &[1]), 10, false);
        d.put_message(1, &message(2, &[1]), 20, false);
        d.put_message(1, &message(3, &[1]), 30, false);
        let r = reply.clone();
        let (t, posts) = tools(move |_, _| r.clone());
        let said = Run::with(true, INTAKE, d.home(), t).sender().unwrap();
        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), requests, "{what}: {said}");
        assert_eq!(
            asked(&posts[0].1).unwrap().1,
            Payload::Case(message(1, &[1]))
        );
        let files = d.home().messages_of(&k.voter).unwrap();
        assert_eq!(files.len(), 3, "{what}: nothing is removed");
        assert!(files.iter().all(|m| !m.ok), "{what}");
        let m = files.iter().find(|m| m.name == first).unwrap();
        assert_eq!(m.due, due, "{what}");
        assert_eq!(m.body, posts[0].1, "{what}: only the due time changes");
        assert!(said.lines().count() == 1, "{what}: {said}");
    }
}

// K15, E7, E10: the file went away, or its `.ok` came, while the answer was on its way.
#[test]
fn an_answer_for_a_file_that_changed_meanwhile() {
    for (meanwhile, left) in [("gone", vec![]), ("acknowledged", vec![true])] {
        for confirmed in [true, false] {
            let d = Scratch::new("meanwhile");
            let k = d.put_key(KeyFileName::Active, 1, INTAKE);
            let name = d.put_message(1, &message(1, &[1]), 0, false);
            let (queued, ok) = (
                d.folder(1).join(name.to_hex()),
                d.folder(1).join(format!("{}.ok", name.to_hex())),
            );
            let (t, _) = tools(move |_, _| {
                if meanwhile == "gone" {
                    std::fs::remove_file(&queued).unwrap();
                } else {
                    std::fs::copy(&queued, &ok).unwrap();
                }
                if confirmed {
                    from_hub(&c3_votes::Answer::case(&name, c3_votes::CaseAnswer::Counts))
                } else {
                    status(403)
                }
            });
            Run::with(true, INTAKE, d.home(), t).sender();
            let files = d.home().messages_of(&k.voter).unwrap();
            let oks: Vec<bool> = files.iter().map(|m| m.ok).collect();
            assert_eq!(oks, left, "{meanwhile}, confirmed {confirmed}");
        }
    }
}

// R13: ten seconds for a whole sender, the deletion after a `410` included.
#[test]
fn the_bound_is_the_whole_senders() {
    assert_eq!(Tools::real().bound, Duration::from_secs(10));
    let d = Scratch::new("bound");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    for i in 1..=9 {
        d.put_message(1, &message(i, &[1]), u64::from(i), false);
    }
    let slow = Duration::from_millis(400);
    let (mut t, posts) = tools(move |_, _| {
        std::thread::sleep(slow);
        status(500)
    });
    t.bound = Duration::from_millis(900);
    let said = Run::with(true, INTAKE, d.home(), t).sender().unwrap();
    {
        let posts = posts.lock().unwrap();
        assert!((1..=2).contains(&posts.len()), "{} requests", posts.len());
        assert!(posts.iter().all(|p| p.2 <= Duration::from_millis(900)));
        if let [a, b] = &posts[..] {
            assert!(b.2 + slow <= a.2 + Duration::from_millis(1), "{:?}", b.2);
        }
        assert!(
            said.contains(" due message(s) not sent (too little of the "),
            "{said}"
        );
    }
    // the forget after a 410 has what is left then, not what was left before the answer
    let (mut t, posts) = tools(move |_, _| {
        std::thread::sleep(slow);
        status(410)
    });
    t.bound = Duration::from_secs(5);
    Run::with(true, INTAKE, d.home(), t).sender().unwrap();
    let posts = posts.lock().unwrap();
    assert_eq!(posts.len(), 2);
    assert!(signer(&posts[1].1).1, "a forget");
    assert!(posts[1].2 + slow <= posts[0].2 + Duration::from_millis(1));
}

// K13 (F41-7): a wait for a lock does not sleep past its end.
#[test]
fn a_wait_for_a_lock_ends_when_it_should() {
    use crate::telemetry::spool::lock_within;
    let d = Scratch::new("lock-end");
    let path = d.0.join("some.lock");
    let _held = lock_within(&path, Duration::ZERO).unwrap().unwrap();
    let least = (0..10)
        .map(|_| {
            let t0 = Instant::now();
            assert!(lock_within(&path, Duration::from_millis(5))
                .unwrap()
                .is_none());
            t0.elapsed()
        })
        .min()
        .unwrap();
    assert!(least < Duration::from_millis(20), "{least:?}");
}

// K13 (F39-6): after a `410` the waits for the key files' lock count, too: the forget gets what is left
// when it goes out, and none goes out when nothing is left.
#[test]
fn a_wait_for_the_lock_counts_against_the_bound() {
    use crate::telemetry::spool::{lock_within, FileLock};
    for (held, forgets) in [(1200u64, 1usize), (4000, 0)] {
        let d = Scratch::new("bound-lock");
        d.put_key(KeyFileName::Active, 1, INTAKE);
        d.put_message(1, &message(1, &[1]), 0, false);
        let path = d.0.join("arena.key.lock");
        let (mut t, posts) = tools(move |_, body| {
            if signer(body).1 {
                return no_answer();
            }
            // another c3 takes the lock while the hub answers
            let lock: FileLock = lock_within(&path, Duration::ZERO).unwrap().unwrap();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(held));
                drop(lock);
            });
            status(410)
        });
        t.bound = Duration::from_secs(3);
        let t0 = Instant::now();
        let said = Run::with(true, INTAKE, d.home(), t).sender().unwrap();
        assert!(
            t0.elapsed() < Duration::from_millis(3600),
            "{:?}",
            t0.elapsed()
        );
        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 1 + forgets, "{said}");
        if let Some(p) = posts.get(1) {
            assert!(p.2 <= Duration::from_millis(1900), "{:?}", p.2);
        }
        // without the lock nothing is retired; with it the deletion waits for the next run
        let there = if forgets == 1 {
            "arena.key.retiring"
        } else {
            "arena.key"
        };
        assert!(d.0.join(there).exists(), "{said}");
        std::thread::sleep(Duration::from_millis(held.saturating_sub(3000) + 200));
    }
}

/// The real file system, which notes every change that is made without the key files' lock being held.
struct UnderLock {
    lock: PathBuf,
    without: Arc<Mutex<Vec<String>>>,
}

impl UnderLock {
    fn look(&self, what: &str, path: &Path) {
        let free = crate::telemetry::spool::lock_within(&self.lock, Duration::ZERO).unwrap();
        if free.is_some() {
            let line = format!("{what} {}", path.display());
            self.without.lock().unwrap().push(line);
        }
    }
}

impl Disk for UnderLock {
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.look("write", path);
        RealDisk.write_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.look("rename", to);
        RealDisk.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.look("remove", path);
        RealDisk.remove_file(path)
    }
    fn remove_folder(&self, path: &Path) -> io::Result<()> {
        self.look("remove folder", path);
        RealDisk.remove_folder(path)
    }
}

// K9, K15 (F39-5): a message is looked for and queued in one hold of the lock, and its file changes after
// an answer in one, so that no late writer puts an earlier due time over the one an answer set.
#[test]
fn a_queued_message_changes_under_the_lock_alone() {
    let records = Scratch::new("under-lock-records");
    write_task(&records.0, "t", 1, true, &[]);
    for answer in [200u16, 429, 400] {
        let d = Scratch::new("under-lock");
        d.put_key(KeyFileName::Active, 1, INTAKE);
        let without: Arc<Mutex<Vec<String>>> = Arc::default();
        let disk = UnderLock {
            lock: d.0.join("arena.key.lock"),
            without: without.clone(),
        };
        let (mut t, posts, _) = hub();
        if answer != 200 {
            let log = posts.clone();
            t.post = Box::new(move |i, b, l| {
                log.lock().unwrap().push((i.into(), b.to_vec(), l));
                status(answer)
            });
        }
        // the due time is chosen under the lock as well
        let (lock, log) = (d.0.join("arena.key.lock"), without.clone());
        t.random = Box::new(move |b| {
            b.fill(0);
            if crate::telemetry::spool::lock_within(&lock, Duration::ZERO)
                .unwrap()
                .is_some()
            {
                log.lock().unwrap().push("the due time".into());
            }
            Ok(())
        });
        let run = Run::with(true, INTAKE, Home::with_disk(&d.0, Box::new(disk)), t);
        assert_eq!(run.after_records(&records.0, &tasks(&["t"])), None);
        run.sender().unwrap();
        assert_eq!(posts.lock().unwrap().len(), 1, "{answer}");
        assert_eq!(*without.lock().unwrap(), Vec::<String>::new(), "{answer}");
        // a second look at the same records leaves what the answer made of it
        let before = d.files();
        assert_eq!(run.after_records(&records.0, &tasks(&["t"])), None);
        assert_eq!(d.files(), before, "{answer}");
    }
}

// ----------------------------------------------------------------------------- 410, C7 and C5

// K19, R28: a `410` retires the key that signed and deletes with it; no further case message goes.
#[test]
fn a_410_retires_the_key_and_deletes() {
    let d = Scratch::new("gone");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    d.put_message(1, &message(1, &[1]), 1, false);
    d.put_message(1, &message(2, &[1]), 2, false);
    let (t, posts, hub) = hub();
    hub.lock()
        .unwrap()
        .voters
        .insert(key(1).voter(), c3_votes::Voter::Retired);
    let said = Run::with(true, INTAKE, d.home(), t).sender().unwrap();
    let kinds: Vec<bool> = (posts.lock().unwrap().iter())
        .map(|p| signer(&p.1).1)
        .collect();
    assert_eq!(kinds, [false, true], "one case message, then the forget");
    let retired = "; the key that signed it was retired here; forget ";
    assert!(said.contains(retired), "{said}");
    assert!(
        said.contains(" due message(s) not sent (HTTP 410"),
        "{said}"
    );
    assert!(d.kept().iter().all(|f| f == "arena-msg/"), "{:?}", d.kept());
}

// K17, G6: every C5 signs with the key `arena.key.retiring` holds in the read right before it. The key
// is put in another one's place between the step before and the request: in the sender's C5, after
// C7's `retire`, and in C4.
#[test]
fn every_forget_is_signed_with_the_key_of_the_read_before_it() {
    // the sender in state retiring: swapped between its first read and C5
    let d = Scratch::new("fresh-sender");
    d.put_key(KeyFileName::Retiring, 1, INTAKE);
    let (mut t, posts) = tools(|_, _| no_answer());
    let path = d.0.clone();
    t.now = Box::new(move || {
        std::fs::write(
            path.join("arena.key.retiring"),
            encode_key_file(&seed(2), OTHER).unwrap(),
        )
        .unwrap();
        NOW
    });
    Run::with(true, INTAKE, d.home(), t).sender().unwrap();
    {
        let posts = posts.lock().unwrap();
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].0, OTHER, "to the intake that key names");
        assert_eq!(signer(&posts[0].1), (key(2).voter(), true));
    }

    // after a 410, and in C4: swapped right after the rename of `retire`
    for by_sender in [true, false] {
        let d = Scratch::new("fresh-c7");
        d.put_key(KeyFileName::Active, 1, INTAKE);
        d.put_message(1, &message(1, &[1]), 0, false);
        let disk = SwapAfterRetire(encode_key_file(&seed(2), OTHER).unwrap());
        let home = Home::with_disk(&d.0, Box::new(disk));
        let (t, posts) = tools(|_, body| {
            if signer(body).1 {
                no_answer()
            } else {
                status(410)
            }
        });
        if by_sender {
            Run::with(true, INTAKE, home, t).sender().unwrap();
        } else {
            assert!(!forget(&home, &t).done);
        }
        let posts = posts.lock().unwrap();
        let last = posts.last().unwrap();
        assert_eq!(posts.len(), 1 + usize::from(by_sender));
        assert_eq!(last.0, OTHER);
        assert_eq!(signer(&last.1), (key(2).voter(), true));
        assert!(d.0.join("arena.key.retiring").exists());
    }

    // and the key that got the 410 is gone meanwhile: nothing more is asked
    let d = Scratch::new("fresh-other");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    d.put_message(1, &message(1, &[1]), 0, false);
    let path = d.0.clone();
    let (t, posts) = tools(move |_, _| {
        std::fs::write(
            path.join("arena.key"),
            encode_key_file(&seed(2), INTAKE).unwrap(),
        )
        .unwrap();
        status(410)
    });
    let said = Run::with(true, INTAKE, d.home(), t).sender();
    assert_eq!(posts.lock().unwrap().len(), 1);
    assert!(d.0.join("arena.key").exists());
    // R45 (F06-6): a `410` whose C7 does nothing still has its clause
    let said = said.expect("the 410 is said");
    let clause = "HTTP 410, not confirmed; left: a message, .ok absent; the key that signed it was not the one here any more";
    assert!(said.ends_with(clause), "{said}");
}

/// After the rename of `retire`, the retiring file holds these bytes.
struct SwapAfterRetire(Vec<u8>);

impl Disk for SwapAfterRetire {
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        RealDisk.write_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        RealDisk.rename(from, to)?;
        if to.ends_with("arena.key.retiring") {
            std::fs::write(to, &self.0)?;
        }
        Ok(())
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        RealDisk.remove_file(path)
    }
    fn remove_folder(&self, path: &Path) -> io::Result<()> {
        RealDisk.remove_folder(path)
    }
}

// K16, K17: a deletion that is not confirmed keeps the key for it alone; the next sender repeats it.
#[test]
fn a_forget_that_is_not_confirmed_stays_to_be_repeated() {
    let d = Scratch::new("unconfirmed");
    let k = d.put_key(KeyFileName::Active, 1, INTAKE);
    d.put_message(1, &message(1, &[1]), 0, false);
    for reply in [no_answer(), status(500), status(200), status(410)] {
        let (t, _) = tools(move |_, _| reply.clone());
        let out = forget(&d.home(), &t);
        assert!(!out.done && !out.deleted, "{out:?}");
        assert!(out.lines[0].ends_with(", not confirmed"), "{out:?}");
        assert_eq!(d.home().read_keys().view, KeyView::Retiring(k.clone()));
    }
    assert_eq!(d.home().messages_of(&k.voter).unwrap().len(), 1);
    let (t, posts, _) = hub();
    let said = Run::with(true, INTAKE, d.home(), t).sender().unwrap();
    let deleted = format!(" at {INTAKE}: HTTP 200, confirmed, 0 case(s) deleted; ");
    assert!(said.contains(&deleted), "{said}");
    assert_eq!(posts.lock().unwrap().len(), 1, "the forget alone");
    assert_eq!(d.home().read_keys().view, KeyView::None);
}

// ------------------------------------------------------------------------------- put-back files

// K16: both files there, one after the other, each to its own hub.
#[test]
fn a_forget_goes_on_until_no_key_file_is_left() {
    let d = Scratch::new("both");
    d.put_key(KeyFileName::Retiring, 1, INTAKE);
    d.put_key(KeyFileName::Active, 2, OTHER);
    d.put_message(2, &message(1, &[1]), 0, false);
    let (t, posts, _) = hub();
    let out = forget(&d.home(), &t);
    assert!(out.done && out.deleted, "{out:?}");
    assert_eq!(out.lines.len(), 2, "{out:?}");
    let asked: Vec<(String, VoterId)> = (posts.lock().unwrap().iter())
        .map(|p| (p.0.clone(), signer(&p.1).0))
        .collect();
    assert_eq!(
        asked,
        [
            (INTAKE.to_string(), key(1).voter()),
            (OTHER.to_string(), key(2).voter())
        ]
    );
    assert!(!key_here(&d.home()));
}

// A backup puts a deleted key back: the hub's `410` ends it again (K19, "Not promised").
#[test]
fn a_put_back_key_ends_at_the_next_message() {
    let d = Scratch::new("putback");
    let (t, _, hub) = hub();
    d.put_key(KeyFileName::Active, 1, INTAKE);
    assert!(forget(&d.home(), &t).done);
    d.put_key(KeyFileName::Active, 1, INTAKE);
    d.put_message(1, &message(1, &[1]), 0, false);
    let run = Run::with(true, INTAKE, d.home(), t);
    let said = run.sender().unwrap();
    let retired = "; the key that signed it was retired here; forget ";
    assert!(said.contains(retired), "{said}");
    assert!(!key_here(&d.home()));
    assert!(hub.lock().unwrap().cases.is_empty());
}

/// Another c3 finishes the deletion right after this one renamed the key.
struct GoneAfterRetire;

impl Disk for GoneAfterRetire {
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        RealDisk.write_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        RealDisk.rename(from, to)?;
        std::fs::remove_file(to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        RealDisk.remove_file(path)
    }
    fn remove_folder(&self, path: &Path) -> io::Result<()> {
        RealDisk.remove_folder(path)
    }
}

// forget-1: a deletion that found a key, and then none, asked nothing: it ends zero and says so.
#[test]
fn a_key_that_is_gone_before_the_forget_is_said() {
    let d = Scratch::new("gone-before");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let (t, posts) = tools(|_, _| panic!("nothing may be sent"));
    let out = forget(&Home::with_disk(&d.0, Box::new(GoneAfterRetire)), &t);
    assert!(out.done && !out.deleted, "{out:?}");
    assert!(out.lines[0].contains("there is no key here"), "{out:?}");
    assert!(posts.lock().unwrap().is_empty());
}

/// Puts a new key back after each of the first `left` removals of the retiring file.
struct PutBack {
    left: AtomicUsize,
    next: AtomicUsize,
}

impl Disk for PutBack {
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        RealDisk.write_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        RealDisk.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        RealDisk.remove_file(path)?;
        let more = self
            .left
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
        if path.ends_with("arena.key.retiring") && more.is_ok() {
            let n = self.next.fetch_add(1, Ordering::SeqCst) as u8;
            std::fs::write(
                path.with_file_name("arena.key"),
                encode_key_file(&seed(n), INTAKE).unwrap(),
            )?;
        }
        Ok(())
    }
    fn remove_folder(&self, path: &Path) -> io::Result<()> {
        RealDisk.remove_folder(path)
    }
}

// R29: at most eight rounds act; the ninth read decides - no key file, zero; a key, nonzero.
#[test]
fn the_ninth_read_of_a_forget_decides() {
    assert_eq!(MAX_ROUNDS, 8);
    // a round retires or deletes, so a key takes two: three put back make four keys, eight rounds
    for (back, done) in [(3, true), (4, false), (99, false)] {
        let d = Scratch::new("rounds");
        d.put_key(KeyFileName::Active, 10, INTAKE);
        let disk = PutBack {
            left: AtomicUsize::new(back),
            next: AtomicUsize::new(11),
        };
        let home = Home::with_disk(&d.0, Box::new(disk));
        let (t, posts, _) = hub();
        let out = forget(&home, &t);
        assert_eq!(out.done, done, "{back} put back: {out:?}");
        assert!(out.deleted);
        assert_eq!(posts.lock().unwrap().len(), 4, "{back} put back");
        assert_eq!(key_here(&home), !done);
        if !done {
            let last = out.lines.last().unwrap();
            assert!(last.contains("after 8 rounds"), "{last}");
        }
    }
}

// ------------------------------------------------------------------------- a failure at every step

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Write,
    Rename,
    RemoveFile,
    RemoveFolder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum When {
    /// Nothing happened.
    Before,
    /// Half of it happened (a write, a folder's removal; a rename or one file's removal has no half).
    At,
    /// All of it happened, and it is reported as failed.
    After,
}

/// Fails once, at the first `op`, then works.
struct Failing {
    op: Op,
    when: When,
    armed: Arc<Mutex<bool>>,
}

impl Failing {
    fn step(
        &self,
        op: Op,
        half: impl FnOnce(),
        whole: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        let mut armed = self.armed.lock().unwrap();
        if op != self.op || !*armed {
            return whole();
        }
        *armed = false;
        match self.when {
            When::Before => {}
            When::At => half(),
            When::After => whole()?,
        }
        Err(io::Error::other("planted"))
    }
}

impl Disk for Failing {
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let half = || std::fs::write(path, &bytes[..bytes.len() / 2]).unwrap();
        self.step(Op::Write, half, || RealDisk.write_new(path, bytes))
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.step(Op::Rename, || {}, || RealDisk.rename(from, to))
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.step(Op::RemoveFile, || {}, || RealDisk.remove_file(path))
    }
    fn remove_folder(&self, path: &Path) -> io::Result<()> {
        let half = || {
            let first = std::fs::read_dir(path).unwrap().flatten().next().unwrap();
            std::fs::remove_file(first.path()).unwrap();
        };
        self.step(Op::RemoveFolder, half, || RealDisk.remove_folder(path))
    }
}

/// A home that fails once at (`op`, `when`), and whether that still lies ahead.
fn failing(d: &Scratch, op: Op, when: When) -> (Home, Arc<Mutex<bool>>) {
    let armed = Arc::new(Mutex::new(true));
    let disk = Failing {
        op,
        when,
        armed: armed.clone(),
    };
    (Home::with_disk(&d.0, Box::new(disk)), armed)
}

const WHENS: [When; 3] = [When::Before, When::At, When::After];

/// No file of a write lies beside its place.
fn nothing_beside(d: &Scratch, what: &str) {
    let f = d.files();
    assert!(!f.iter().any(|n| n.contains(".tmp")), "{what}: {f:?}");
}

// K4, K2: a key is written whole or not at all; a failed `make` gives no mark and says why, and the
// next run makes or finds one.
#[test]
fn a_failure_while_the_key_is_made() {
    for op in [Op::Write, Op::Rename] {
        for when in WHENS {
            let what = format!("{op:?} {when:?}");
            let d = Scratch::new("fail-make");
            let (home, armed) = failing(&d, op, when);
            let (t, _) = tools(|_, _| no_answer());
            let run = Run::with(true, INTAKE, home, t);
            let (k, line) = run.start();
            assert!(!*armed.lock().unwrap(), "{what}: the step was reached");
            assert_eq!(k, None, "{what}");
            let line = line.unwrap();
            let none = "arena votes: no mark for this consultation (";
            assert!(line.starts_with(none), "{what}: {line}");
            assert!(line.contains("planted"), "{what}: {line}");
            nothing_beside(&d, &what);
            let view = d.home().read_keys().view;
            let there = (op, when) == (Op::Rename, When::After);
            assert_eq!(view != KeyView::None, there, "{what}: {view:?}");
            let (k, line) = run.start();
            assert!(k.is_some() && line.is_none(), "{what}: {line:?}");
        }
    }
    // no random bytes: no key
    let d = Scratch::new("fail-random");
    let (mut t, _) = tools(|_, _| no_answer());
    t.random = Box::new(|_| Err("the system gave no random bytes".into()));
    let (k, line) = Run::with(true, INTAKE, d.home(), t).start();
    assert_eq!(k, None);
    assert!(line.unwrap().contains("random"));
    assert!(d.kept().is_empty());
}

// K4, K9: a snapshot is queued whole or not at all; a failure says one line and the next reading of
// the task makes it.
#[test]
fn a_failure_while_a_snapshot_is_queued() {
    let records = Scratch::new("fail-queue-records");
    write_task(&records.0, "t", 1, true, &[]);
    for op in [Op::Write, Op::Rename] {
        for when in WHENS {
            let what = format!("{op:?} {when:?}");
            let d = Scratch::new("fail-queue");
            let k = d.put_key(KeyFileName::Active, 1, INTAKE);
            let (home, armed) = failing(&d, op, when);
            let (t, _) = tools(|_, _| no_answer());
            let run = Run::with(true, INTAKE, home, t);
            let line = run.after_records(&records.0, &tasks(&["t"])).unwrap();
            assert!(!*armed.lock().unwrap(), "{what}");
            assert_eq!(
                line,
                "arena votes: 1 case(s): could not be queued (planted)"
            );
            nothing_beside(&d, &what);
            let there = (op, when) == (Op::Rename, When::After);
            let made = d.home().messages_of(&k.voter).unwrap().len();
            assert_eq!(made, usize::from(there), "{what}");
            assert_eq!(run.after_records(&records.0, &tasks(&["t"])), None);
            assert_eq!(d.home().messages_of(&k.voter).unwrap().len(), 1, "{what}");
        }
    }
    // the folder of the messages cannot be made: the same
    let d = Scratch::new("fail-folder");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    std::fs::write(d.0.join("arena-msg"), "a file in its place").unwrap();
    let (t, _) = tools(|_, _| no_answer());
    let line = Run::with(true, INTAKE, d.home(), t)
        .after_records(&records.0, &tasks(&["t"]))
        .unwrap();
    assert!(line.contains("1 case(s): could not be queued ("), "{line}");
}

// mark-1: what C2 did not do for a case is said - a queued copy beside its `.ok` and an older message that
// cannot be removed, a file of the case that cannot be read.
#[test]
fn what_c2_did_not_do_is_said() {
    let records = Scratch::new("undone-records");
    let d = Scratch::new("undone");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let run = |home: Home| {
        let (t, _) = tools(|_, _| no_answer());
        Run::with(true, INTAKE, home, t).after_records(&records.0, &tasks(&["t"]))
    };
    let failed = || run(failing(&d, Op::RemoveFile, When::Before).0);
    let said = |what: &str| Some(format!("arena votes: 1 case(s): {what}"));
    write_task(&records.0, "t", 1, true, &[]);
    assert_eq!(run(d.home()), None);
    let first = queued_file(&d, 1);
    let ok = first.with_extension("ok");
    std::fs::copy(&first, &ok).unwrap();
    let copy = "a queued copy beside its .ok could not be removed (planted)";
    assert_eq!(failed(), said(copy));
    assert_eq!(run(d.home()), None);
    assert!(!first.exists() && ok.exists(), "{:?}", d.kept());

    write_task(&records.0, "t", 1, true, &["again"]);
    let older = "an older message of the case could not be removed (planted)";
    assert_eq!(failed(), said(older));
    assert!(ok.exists(), "{:?}", d.kept());

    let second = (std::fs::read_dir(d.folder(1)).unwrap().flatten())
        .map(|e| e.path())
        .find(|p| *p != ok)
        .unwrap();
    std::fs::remove_file(&second).unwrap();
    std::fs::create_dir(&second).unwrap();
    let unread = "withheld: a file of the case cannot be read";
    assert_eq!(run(d.home()), said(unread));
}

// K4, K15: the change after an answer fails: the sender says it and goes on; the message is sent again
// later, which changes nothing at the hub.
#[test]
fn a_failure_after_an_answer() {
    for (op, reply) in [
        (Op::Rename, None),
        (Op::Write, Some(status(403))),
        (Op::Rename, Some(status(403))),
    ] {
        for when in WHENS {
            let what = format!("{op:?} {when:?} {reply:?}");
            let d = Scratch::new("fail-answer");
            let k = d.put_key(KeyFileName::Active, 1, INTAKE);
            d.put_message(1, &message(1, &[1]), 1, false);
            d.put_message(1, &message(2, &[1]), 2, false);
            let (home, armed) = failing(&d, op, when);
            let mem = Arc::new(Mutex::new(MemHub::default()));
            let m = mem.clone();
            let r = reply.clone();
            let (t, posts) = tools(move |_, body| {
                r.clone()
                    .unwrap_or_else(|| from_hub(&m.lock().unwrap().answer(body)))
            });
            let run = Run::with(true, INTAKE, home, t);
            let said = run.sender().unwrap();
            assert!(!*armed.lock().unwrap(), "{what}");
            assert!(said.contains(" failed (planted)"), "{what}: {said}");
            assert_eq!(posts.lock().unwrap().len(), 2, "{what}: it goes on");
            nothing_beside(&d, &what);
            let files = d.home().messages_of(&k.voter).unwrap();
            assert_eq!(files.len(), 2, "{what}: no message is lost");
            run.sender();
            if reply.is_none() {
                let files = d.home().messages_of(&k.voter).unwrap();
                assert!(files.iter().all(|m| m.ok), "{what}");
                assert_eq!(mem.lock().unwrap().cases.len(), 2, "{what}");
            }
        }
    }
}

// K4, K13: what the sender cannot remove it says; the rest goes on, and the next sender removes it.
#[test]
fn a_failure_while_the_sender_cleans_up() {
    for op in [Op::RemoveFile, Op::RemoveFolder] {
        for when in WHENS {
            let what = format!("{op:?} {when:?}");
            let d = Scratch::new("fail-clean");
            let k = d.put_key(KeyFileName::Active, 1, INTAKE);
            d.put_message(1, &message(1, &[1]), 1, false);
            d.put_message(2, &message(1, &[1]), 1, false);
            std::fs::write(d.folder(1).join("garbage"), "x").unwrap();
            let (home, _) = failing(&d, op, when);
            let (t, posts, _) = hub();
            let run = Run::with(true, INTAKE, home, t);
            let said = run.sender().unwrap();
            assert!(
                said.contains("1 file(s) could not be removed (planted)"),
                "{said}"
            );
            assert_eq!(posts.lock().unwrap().len(), 1, "{what}: the due one goes");
            run.sender();
            assert!(!d.folder(2).exists(), "{what}");
            assert!(!d.folder(1).join("garbage").exists(), "{what}");
            assert_eq!(d.home().messages_of(&k.voter).unwrap().len(), 1);
        }
    }
}

// K4, K16: C4 stops nonzero at the step that fails, never loses the key before the hub confirmed, and
// the command run again finishes.
#[test]
fn a_failure_at_every_step_of_a_forget() {
    for op in [Op::Rename, Op::RemoveFolder, Op::RemoveFile] {
        for when in WHENS {
            let what = format!("{op:?} {when:?}");
            let d = Scratch::new("fail-forget");
            d.put_key(KeyFileName::Active, 1, INTAKE);
            d.put_message(1, &message(1, &[1]), 0, true);
            d.put_message(1, &message(2, &[1]), 0, true);
            let (home, armed) = failing(&d, op, when);
            let (t, posts, hub) = hub();
            for i in 1..=2 {
                let signed = key(1).sign(&Payload::Case(message(i, &[1])));
                hub.lock().unwrap().answer(&signed.body);
            }
            let out = forget(&home, &t);
            assert!(!*armed.lock().unwrap(), "{what}");
            assert!(!out.done, "{what}: {out:?}");
            assert!(out.lines[0].contains("planted"), "{what}: {out:?}");
            let asked = posts.lock().unwrap().len();
            assert_eq!(asked, usize::from(op != Op::Rename), "{what}");
            assert_eq!(out.deleted, op != Op::Rename, "{what}: {out:?}");
            // only the last removal, done and reported as failed, leaves no key
            let gone = (op, when) == (Op::RemoveFile, When::After);
            assert_eq!(key_here(&home), !gone, "{what}");
            let again = forget(&home, &t);
            assert!(again.done, "{what}: {again:?}");
            assert!(hub.lock().unwrap().cases.is_empty(), "{what}");
            assert!(d.kept().iter().all(|f| f == "arena-msg/"), "{what}");
        }
    }
}

// K7, K19: the `retire` after a `410` fails: said, nothing is deleted with a key that is still active.
#[test]
fn a_failure_while_a_410_retires() {
    // a rename may take effect and fail (F57-5): the line holds for both
    for (when, view) in [
        (When::Before, KeyView::Active as fn(_) -> _),
        (When::After, KeyView::Retiring),
    ] {
        let d = Scratch::new("fail-410");
        let k = d.put_key(KeyFileName::Active, 1, INTAKE);
        d.put_message(1, &message(1, &[1]), 0, false);
        let (home, _) = failing(&d, Op::Rename, when);
        let (t, posts) = tools(|_, _| status(410));
        let said = Run::with(true, INTAKE, home, t).sender().unwrap();
        let failed = "; this run could not confirm that the key that signed it is retired (";
        assert!(said.contains(failed), "{said}");
        assert_eq!(posts.lock().unwrap().len(), 1);
        assert_eq!(d.home().read_keys().view, view(k));
    }
}

// -------------------------------------------------------------------- what is shown, the notice

// K21: no `Debug` and no line holds a seed.
#[test]
fn no_seed_in_a_debug_or_a_line() {
    let d = Scratch::new("debug");
    d.put_key(KeyFileName::Active, 0xa7, INTAKE);
    d.put_message(0xa7, &message(1, &[1]), 0, false);
    let read = d.home().read_keys();
    assert!(read.file.is_some());
    let (t, _) = tools(|_, _| no_answer());
    let run = Run::with(true, INTAKE, d.home(), t);
    let (t, _) = tools(|_, _| no_answer());
    let all = format!(
        "{read:?}{:?}{:?}{:?}{}{}{:?}",
        run.start(),
        run.sender(),
        sent(&d.home(), INTAKE),
        status_line(&d.home(), INTAKE),
        key_trouble(&d.home(), INTAKE).unwrap_or_default(),
        forget(&d.home(), &t),
    );
    assert!(all.contains(INTAKE), "{all}");
    no_seed(&all, &[0xa7]);
}

// K25, K27 (R57): whatever ends `--confirm-github`, C3 puts the nonce into no line and no file, and the
// seed into no line and no file but the key's.
#[test]
fn a_github_command_says_and_stores_no_nonce_and_no_seed() {
    use c3_votes::LinkState::{Confirmed, Gone, Pending};
    let nonce = "c4".repeat(16);
    for (last, end) in [
        (Confirmed, ": confirmed - "),
        (Gone, ": gone - "),
        (Pending, "not confirmed within ten minutes; "),
    ] {
        let d = Scratch::new("gh-nonce-kept");
        d.put_key(KeyFileName::Active, 0xa7, INTAKE);
        let (mut t, posts) = polled(move |_, name, _| state(name, last));
        t.random = Box::new(|b| {
            b.fill(0xc4);
            Ok(())
        });
        let (zero, lines) = github(true, &d.home(), &t, &ALLOWED, INTAKE);
        assert_eq!(zero, last == Confirmed);
        assert!(lines[4].contains(end), "{lines:?}");
        let sent = posts.lock().unwrap()[0].1.clone();
        assert_eq!(github_payload(&sent).2, nonce, "the nonce looked for");
        let said = format!("{lines:?}");
        assert!(!said.to_lowercase().contains(&nonce), "{said}");
        no_seed(&said, &[0xa7]);
        let files = d.files();
        assert!(files.contains("arena.key"), "{files:?}");
        for file in files {
            let bytes = std::fs::read(d.0.join(&file)).unwrap();
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.to_lowercase().contains(&nonce), "{file}");
            assert!(!bytes.windows(16).any(|w| w == [0xc4; 16]), "{file}");
            if file != "arena.key" {
                no_seed(&text, &[0xa7]);
            }
        }
    }
}

// R57, R46: nothing is taken out of what the hub sent. The nonce is no secret: a hub that repeats it has
// it printed as it came - its words on one line without control characters, at most 200 of them, its
// address when R52 allows it -, also in the line of the forget after a `410`.
#[test]
fn what_a_hub_repeats_is_printed_as_it_came() {
    let repeats = |status: u16, nonce: &str| Reply {
        body: json!({ "error": format!("no\n\u{7}attempt {nonce} {}", "w".repeat(300)) })
            .to_string()
            .into_bytes(),
        ..self::status(status)
    };
    let nonce = "c4".repeat(16);
    let start = format!("no attempt {nonce} ");
    let words = format!("{start}{}", "w".repeat(200 - start.len()));
    for last in [400, 410] {
        let d = Scratch::new("gh-repeats");
        d.put_key(KeyFileName::Active, 1, INTAKE);
        let of_attempt = nonce.clone();
        let (mut t, _) = tools(move |_, body| match github_payload(body) {
            ("link", name, nonce) => ok(c3_votes::Answer::link(
                &name,
                &Code::from_bits(5),
                &format!("{PAGE}?n={nonce}"),
                600,
            )),
            ("link_status", _, nonce) => repeats(last, &nonce),
            _ => repeats(500, &of_attempt),
        });
        t.random = Box::new(|b| {
            b.fill(0xc4);
            Ok(())
        });
        let (zero, lines) = github(true, &d.home(), &t, &ALLOWED, INTAKE);
        assert!(!zero);
        let address = format!("\narena votes:   page: {PAGE}?n={nonce}\n");
        assert!(lines[0].contains(&address), "{lines:?}");
        let status = format!("link_status at {INTAKE}: HTTP {last}: {words}");
        assert!(lines[4].starts_with(&status), "{lines:?}");
        if last == 410 {
            let forget = format!(" at {INTAKE}: HTTP 500: {words}, not confirmed");
            assert!(lines[5].starts_with("forget ") && lines[5].ends_with(&forget));
        }
    }
}

// K20: the commands that only show create nothing, not even in a home that is not there.
#[test]
fn looking_creates_nothing() {
    let d = Scratch::new("look");
    let home = Home::at(&d.0.join("not-there"));
    assert_eq!(
        sent(&home, INTAKE),
        [
            format!(
                "Arena votes, word for word as the files under {} hold them (no key here), as read just now, without the lock.",
                home.message_dir().display()
            ),
            "There is none.".to_string()
        ]
    );
    assert_eq!(
        status_line(&home, INTAKE),
        "arena votes: 0 queued, 0 acknowledged by the hub (no key here)"
    );
    assert_eq!(key_trouble(&home, INTAKE), None);
    assert!(!key_here(&home));
    assert!(d.files().is_empty());
    // queued and acknowledged, each with its state
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let a = d.put_message(1, &message(1, &[1]), NOW, false);
    let b = d.put_message(1, &message(2, &[1]), NOW, true);
    let c = d.put_message(2, &message(1, &[1]), NOW, false);
    let before = d.files();
    let shown = sent(&d.home(), INTAKE).join("\n");
    for line in [
        format!("{} - queued, due 2027-01-15 08:00 UTC", a.to_hex()),
        format!("{} - acknowledged by the hub", b.to_hex()),
        format!("{} - queued; its key is not here", c.to_hex()),
    ] {
        assert!(shown.contains(&line), "{line}\n{shown}");
    }
    assert_eq!(d.files(), before);
}

// K7, R18, R32: the notice names the votes, once, to a new home and to one that has the old marker;
// the level is written only after it went out; a marker that cannot be read shows nothing.
#[test]
fn the_notice_names_the_votes_once() {
    use crate::telemetry::show_first_run_notice_in as show;
    struct Broken;
    impl io::Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("closed"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let said = |dir: &Path| {
        let mut out = Vec::new();
        show(dir, &mut out);
        String::from_utf8(out).unwrap()
    };
    let claims = [
        "a signed message goes to https://xelth.com/T/, or to the intake CODEX_CONSULT_TELEMETRY_URL names",
        "which were refuted, who reported such a problem as a lesser one",
        "Some messages hold the fingerprints and no model names",
        "a case that is too large goes out as its own fingerprint",
        "model names and numbers",
        "fingerprints of the case's records that only this machine's key can make",
        "signed with a key made on this machine",
        "nothing in them says whose it is",
        "no text, no path, no name of a project or a person, no time",
        "32-digit mark into a consultation's ledger entry",
        "which you may commit",
        "CODEX_CONSULT_TELEMETRY=off",
        "no switch of their own",
        "`c3 arena --sent` shows the messages here word for word",
        "`c3 arena --forget` asks the hub to delete them, which takes the key",
    ];
    let level = |d: &Scratch| std::fs::read_to_string(d.0.join("notice-shown")).ok();

    let new = Scratch::new("notice-new");
    show(&new.0, &mut Broken);
    assert_eq!(level(&new), None, "what could not be printed was not shown");
    let whole = said(&new.0);
    assert!(whole.starts_with("C3 telemetry is on."), "{whole}");
    let old = Scratch::new("notice-old");
    std::fs::write(old.0.join("notice-shown"), "1").unwrap();
    let part = said(&old.0);
    assert!(!part.contains("C3 telemetry is on."), "{part}");
    for (text, d) in [(&whole, &new), (&part, &old)] {
        for c in claims {
            assert!(text.contains(c), "{c}\n{text}");
        }
        assert!(!text.to_lowercase().contains("github"), "{text}");
        assert_eq!(level(d).as_deref(), Some("2"));
        assert_eq!(said(&d.0), "", "once");
    }
    assert!(whole.contains(part.trim_end()));
    assert!(whole.contains("backups keep what was deleted for up to 14 days"));
    assert!(!whole.contains("everything this installation"), "{whole}");
    let unread = Scratch::new("notice-unread");
    std::fs::create_dir(unread.0.join("notice-shown")).unwrap();
    assert_eq!(said(&unread.0), "");
}

// K7: the switch of the unit tests' own build: no test of this crate votes from this machine's home.
#[test]
fn a_unit_test_never_reads_itself_allowed() {
    assert!(!Run::read(Some(true)).allowed());
    const { assert!(BUILD_ON) };
}

// R11: owner-only files and folders.
#[cfg(unix)]
#[test]
fn the_files_are_the_owners_alone() {
    use std::os::unix::fs::PermissionsExt;
    let d = Scratch::new("mode");
    let records = Scratch::new("mode-records");
    std::fs::set_permissions(&d.0, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (mut t, _) = tools(|_, _| no_answer());
    t.random = Box::new(|b| {
        b.fill(1);
        Ok(())
    });
    let run = Run::with(true, INTAKE, d.home(), t);
    let k = run.start().0.unwrap();
    write_task(&records.0, "t", 1, true, &[]);
    assert_eq!(run.after_records(&records.0, &tasks(&["t"])), None);
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&d.0), 0o700);
    assert_eq!(mode(&d.0.join("arena.key")), 0o600);
    assert_eq!(mode(&d.folder(1)), 0o700);
    let m = &d.home().messages_of(&k.voter).unwrap()[0];
    assert_eq!(mode(&d.folder(1).join(m.file_name())), 0o600);
}

// The sentences of `--sent` and `--status` in the states in which they are easiest to get wrong: a
// deletion that is not confirmed, a key file that cannot be read, files that cannot be read.
#[test]
fn what_is_shown_is_true_in_every_state() {
    let d = Scratch::new("shown");
    d.put_key(KeyFileName::Retiring, 1, INTAKE);
    let name = d.put_message(1, &message(1, &[1]), NOW, false).to_hex();
    let shown = || sent(&d.home(), INTAKE).join("\n");
    let text = shown();
    assert!(
        text.contains("(a key here is kept to delete the votes sent with it to"),
        "{text}"
    );
    assert!(text.contains(&format!(
        "{name} - queued; its key is kept to delete the votes sent with it"
    )));
    std::fs::write(d.0.join("arena.key.retiring"), "x").unwrap();
    let text = shown();
    assert!(
        text.contains(
            "holds no key, or cannot be read now, and a run that finds it so sends nothing"
        ),
        "{text}"
    );
    assert!(text.contains(&format!(
        "{name} - queued; which keys are here cannot be told now"
    )));
    // the one message cannot be read: not "There is none."
    std::fs::remove_file(d.folder(1).join(&name)).unwrap();
    std::fs::create_dir(d.folder(1).join(&name)).unwrap();
    let text = shown();
    assert!(text.contains("Not shown: 1 more file(s)"), "{text}");
    assert!(!text.contains("There is none"), "{text}");
    let line = status_line(&d.home(), INTAKE);
    assert!(
        line.contains("0 queued, 0 acknowledged by the hub, 1 more file(s)"),
        "{line}"
    );
}

// K5, R27: a sender that finds a retiring key, or an active one that is not this run's, removes
// nothing - no other voter's folder, no garbage, no queued half of a pair.
#[test]
fn a_sender_without_a_usable_key_removes_nothing() {
    for (file, intake) in [
        (KeyFileName::Retiring, INTAKE),
        (KeyFileName::Active, OTHER),
    ] {
        let d = Scratch::new("no-remove");
        d.put_key(file, 1, intake);
        d.put_message(1, &message(1, &[1]), 0, false);
        d.put_message(1, &message(1, &[1]), 0, true);
        d.put_message(2, &message(1, &[1]), 0, false);
        std::fs::write(d.folder(1).join("garbage"), "x").unwrap();
        let before = d.kept();
        let (t, posts) = tools(|_, _| no_answer());
        Run::with(true, INTAKE, d.home(), t).sender();
        assert_eq!(d.kept(), before, "{file:?}");
        let posts = posts.lock().unwrap();
        // the retiring key asks for its deletion, and sends no case message
        assert!(posts.iter().all(|p| signer(&p.1).1), "{file:?}");
        assert_eq!(posts.len(), usize::from(file == KeyFileName::Retiring));
    }
}

// K9, E10: C2 finds both `<name>` and `<name>.ok`: the `.ok` stands, the queued one goes, unsent.
#[test]
fn a_snapshot_found_queued_and_acknowledged_stays_acknowledged() {
    let d = Scratch::new("pair");
    let records = Scratch::new("pair-records");
    let k = d.put_key(KeyFileName::Active, 1, INTAKE);
    write_task(&records.0, "t", 1, true, &[]);
    let (t, posts) = tools(|_, _| panic!("nothing may be sent"));
    let run = Run::with(true, INTAKE, d.home(), t);
    assert_eq!(run.after_records(&records.0, &tasks(&["t"])), None);
    let name = d.home().messages_of(&k.voter).unwrap()[0].file_name();
    let queued = d.folder(1).join(&name);
    let ok = d.folder(1).join(format!("{name}.ok"));
    std::fs::copy(&queued, &ok).unwrap();
    assert_eq!(run.after_records(&records.0, &tasks(&["t"])), None);
    assert!(!queued.exists() && ok.exists(), "{:?}", d.kept());
    assert!(posts.lock().unwrap().is_empty());
}

// R38: the votes read the two files as they are: a stored link that no event names is the local
// table's alone, so the message is the pure snapshot of the raw values.
#[test]
fn the_snapshot_is_made_of_the_raw_files() {
    let d = Scratch::new("raw");
    let records = Scratch::new("raw-records");
    let k = d.put_key(KeyFileName::Active, 1, INTAKE);
    write_task(&records.0, "t", 1, true, &[]);
    let path = records.0.join("t").join("findings.json");
    let mut findings: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    findings["findings"][1]["same_as"] = json!("F1");
    std::fs::write(&path, findings.to_string()).unwrap();
    let sessions: Value =
        serde_json::from_slice(&std::fs::read(records.0.join("t").join("sessions.json")).unwrap())
            .unwrap();
    let pure = |findings: &Value| {
        let cases = c3_votes_client::cases::read_task(
            "t",
            &sessions,
            findings,
            &key(1),
            c3_votes_client::RULES,
            &super::tables(),
            &crate::arena::LocalIdentity,
        )
        .unwrap();
        match c3_votes_client::cases::snapshot(&cases[0]) {
            c3_votes_client::cases::Snapshot::Message(m) => m,
            other => panic!("{other:?}"),
        }
    };
    let raw = pure(&findings);
    // the link written into the history, as the table's loader reads it, makes another message
    let mut linked = findings.clone();
    linked["findings"][1]["history"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "status": "proposed", "by": "coordinator", "same_as": "F1" }));
    assert_ne!(pure(&linked), raw, "the two readings differ here");
    let (t, _) = tools(|_, _| no_answer());
    let run = Run::with(true, INTAKE, d.home(), t);
    assert_eq!(run.after_records(&records.0, &tasks(&["t"])), None);
    let made = d.home().messages_of(&k.voter).unwrap();
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].message, raw);
}

// ------------------------------------------------------------- R43-R46 (handoffs 47-49)

/// A file that cannot be read while this value lives (Windows: no sharing; elsewhere: no permission).
struct DenyRead {
    #[cfg(windows)]
    _file: std::fs::File,
    #[cfg(not(windows))]
    path: PathBuf,
}

#[cfg(not(windows))]
impl Drop for DenyRead {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(0o600));
    }
}

/// `None` where reading cannot be denied (a user who reads everything).
fn deny_reading(path: &Path) -> Option<DenyRead> {
    #[cfg(windows)]
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        DenyRead {
            _file: std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(path)
                .unwrap(),
        }
    };
    #[cfg(not(windows))]
    let held = {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
        DenyRead {
            path: path.to_path_buf(),
        }
    };
    std::fs::read(path).is_err().then_some(held)
}

/// The case message bodies that were posted (no `forget`).
fn case_bodies(posts: &Posts) -> Vec<Vec<u8>> {
    (posts.lock().unwrap().iter())
        .filter(|p| !signer(&p.1).1)
        .map(|p| p.1.clone())
        .collect()
}

/// The only file of the key of `n`'s folder that is no `.ok`.
fn queued_file(d: &Scratch, n: u8) -> PathBuf {
    let mut q: Vec<PathBuf> = std::fs::read_dir(d.folder(n))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_none_or(|e| e != "ok"))
        .collect();
    assert_eq!(q.len(), 1, "{:?}", d.kept());
    q.pop().unwrap()
}

// R43 (a) (F07-3, F04-2): the sender's local phase - key read, listing, removals, the due payloads read
// - is one hold of `arena.key.lock`, so no removal is made while the lock is free.
#[test]
fn r43_the_senders_removals_are_made_under_the_lock() {
    for active in [true, false] {
        let d = Scratch::new("c0-hold");
        d.put_message(2, &message(1, &[1]), 0, false);
        if active {
            d.put_key(KeyFileName::Active, 1, INTAKE);
            d.put_message(1, &message(2, &[2]), 0, false);
            std::fs::write(d.folder(1).join("junk"), b"no message").unwrap();
        }
        let without: Arc<Mutex<Vec<String>>> = Arc::default();
        let disk = UnderLock {
            lock: d.0.join("arena.key.lock"),
            without: without.clone(),
        };
        let (t, _, _) = hub();
        Run::with(true, INTAKE, Home::with_disk(&d.0, Box::new(disk)), t).sender();
        assert_eq!(
            *without.lock().unwrap(),
            Vec::<String>::new(),
            "active {active}"
        );
        assert!(!d.folder(2).exists(), "{:?}", d.kept());
        assert!(!d.folder(1).join("junk").exists(), "{:?}", d.kept());
    }
}

/// After the first message file is renamed into its place, a second actor retires the key (between
/// two holds of C2).
struct RetireAfterQueue(AtomicUsize);

impl Disk for RetireAfterQueue {
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        RealDisk.write_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        RealDisk.rename(from, to)?;
        let home = to.parent().and_then(Path::parent).and_then(Path::parent);
        if let Some(home) = home.filter(|h| h.join("arena-msg").is_dir()) {
            if to.starts_with(home.join("arena-msg")) && self.0.fetch_add(1, Ordering::SeqCst) == 0
            {
                std::fs::rename(home.join("arena.key"), home.join("arena.key.retiring"))?;
            }
        }
        Ok(())
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        RealDisk.remove_file(path)
    }
    fn remove_folder(&self, path: &Path) -> io::Result<()> {
        RealDisk.remove_folder(path)
    }
}

// R43 (b) (F02-6): C2 decides each file on a key read taken in the hold it writes under; a key retired
// between two of its holds gets no message.
#[test]
fn r43_c2_decides_each_file_on_a_read_in_its_hold() {
    let records = Scratch::new("c2-hold-records");
    write_task(&records.0, "t1", 1, true, &[]);
    write_task(&records.0, "t2", 1, true, &[]);
    let d = Scratch::new("c2-hold");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let (t, _) = tools(|_, _| status(503));
    let home = Home::with_disk(&d.0, Box::new(RetireAfterQueue(AtomicUsize::new(0))));
    let run = Run::with(true, INTAKE, home, t);
    run.after_records(&records.0, &tasks(&["t1", "t2"]));
    assert!(d.0.join("arena.key.retiring").exists());
    let files: Vec<String> = (d.kept().into_iter())
        .filter(|f| f.starts_with("arena-msg/"))
        .collect();
    assert_eq!(
        files.len(),
        1,
        "a message queued after its key was retired: {files:?}"
    );
}

// R43 (d) (F04-6): the time a request may take is read after the step that blocked before it.
#[test]
fn r43_the_time_left_is_read_after_a_blocking_step() {
    let d = Scratch::new("left-after-block");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    d.put_message(1, &message(1, &[1]), 0, false);
    let (mut t, posts, _) = hub();
    t.bound = Duration::from_secs(3);
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    t.now = Box::new(move || {
        if c.fetch_add(1, Ordering::SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(800));
        }
        NOW
    });
    Run::with(true, INTAKE, d.home(), t).sender();
    let left = posts.lock().unwrap()[0].2;
    assert!(left <= Duration::from_millis(2300), "{left:?}");
}

// R44 (F07-1, F49-2): what is there of a message is read from its content - an `.ok` that is no message
// acknowledges nothing: a confirmed answer renames the queued file over it, and any other answer
// keeps the queued file.
#[test]
fn r44_an_ok_that_is_no_message_acknowledges_nothing() {
    for answer in [200u16, 503] {
        let d = Scratch::new("ok-no-message");
        d.put_key(KeyFileName::Active, 1, INTAKE);
        let name = d.put_message(1, &message(1, &[1]), 0, false).to_hex();
        let (queued, ok) = (
            d.folder(1).join(&name),
            d.folder(1).join(format!("{name}.ok")),
        );
        let bytes = std::fs::read(&queued).unwrap();
        let (mut t, posts, hub) = hub();
        let at = ok.clone();
        t.post = Box::new(move |intake, body, left| {
            posts
                .lock()
                .unwrap()
                .push((intake.into(), body.to_vec(), left));
            std::fs::write(&at, b"a stranger's bytes").unwrap();
            match answer {
                200 => from_hub(&hub.lock().unwrap().answer(body)),
                s => status(s),
            }
        });
        Run::with(true, INTAKE, d.home(), t).sender();
        if answer == 200 {
            assert_eq!(std::fs::read(&ok).unwrap(), bytes, "{answer}");
            assert!(!queued.exists(), "{answer}");
        } else {
            assert_eq!(std::fs::read(&queued).unwrap(), bytes, "{answer}: lost");
        }
    }
}

// R44 (F02-2, F49-2): C2 replaces a queued file that is no message, and writes beside an `.ok` that is
// none.
#[test]
fn r44_c2_replaces_what_is_no_message() {
    let records = Scratch::new("c2-no-message-records");
    write_task(&records.0, "t", 1, true, &[]);
    let d = Scratch::new("c2-no-message");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let (t, _) = tools(|_, _| status(503));
    let run = Run::with(true, INTAKE, d.home(), t);
    assert_eq!(run.after_records(&records.0, &tasks(&["t"])), None);
    let queued = queued_file(&d, 1);
    let ok = queued.with_extension("ok");
    let bytes = std::fs::read(&queued).unwrap();
    for at_ok in [false, true] {
        if at_ok {
            std::fs::remove_file(&queued).unwrap();
            std::fs::write(&ok, b"no message").unwrap();
        } else {
            std::fs::write(&queued, b"no message").unwrap();
        }
        assert_eq!(run.after_records(&records.0, &tasks(&["t"])), None);
        assert_eq!(
            std::fs::read(&queued).ok(),
            Some(bytes.clone()),
            "at_ok {at_ok}"
        );
        let _ = std::fs::remove_file(&ok);
    }
}

// R44, E10 (F47-5): an `.ok` that cannot be read withholds its queued copy from sending and from
// removal; once it can be read, the queued copy goes, unsent.
#[test]
fn r44_an_ok_that_cannot_be_read_withholds_its_queued_copy() {
    let d = Scratch::new("ok-unreadable");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let m = message(1, &[1]);
    let name = d.put_message(1, &m, 0, false).to_hex();
    d.put_message(1, &m, 0, true);
    let (queued, ok) = (
        d.folder(1).join(&name),
        d.folder(1).join(format!("{name}.ok")),
    );
    let Some(held) = deny_reading(&ok) else {
        return;
    };
    let before = d.kept();
    let (t, posts, _) = hub();
    let said = Run::with(true, INTAKE, d.home(), t).sender().unwrap();
    assert_eq!(
        said,
        "arena votes: 1 message file(s) could not be read and were left"
    );
    assert!(
        case_bodies(&posts).is_empty(),
        "sent beside an `.ok` that cannot be read"
    );
    assert_eq!(d.kept(), before);
    drop(held);
    let (t, posts, _) = hub();
    Run::with(true, INTAKE, d.home(), t).sender();
    assert!(case_bodies(&posts).is_empty());
    assert!(!queued.exists() && ok.exists(), "{:?}", d.kept());
}

// R44, E10 before K6 (F47-4, F02-2): prune never removes an `.ok` while a file named `<name>` is listed -
// readable or not; the sender then removes the queued copy, unsent.
#[test]
fn r44_prune_leaves_an_ok_whose_queued_copy_is_listed() {
    for unreadable in [false, true] {
        let records = Scratch::new("prune-pair-records");
        write_task(&records.0, "t", 1, true, &[]);
        let d = Scratch::new("prune-pair");
        d.put_key(KeyFileName::Active, 1, INTAKE);
        let (t, posts, _) = hub();
        let run = Run::with(true, INTAKE, d.home(), t);
        assert_eq!(run.after_records(&records.0, &tasks(&["t"])), None);
        let a = queued_file(&d, 1);
        let a_bytes = std::fs::read(&a).unwrap();
        run.sender().unwrap();
        let a_ok = a.with_extension("ok");
        assert!(a_ok.exists() && !a.exists(), "{:?}", d.kept());
        // a backup puts the queued copy back beside its `.ok`
        std::fs::write(&a, &a_bytes).unwrap();
        let held = if unreadable {
            match deny_reading(&a) {
                Some(h) => Some(h),
                None => continue,
            }
        } else {
            None
        };
        write_task(&records.0, "t", 1, true, &["more"]);
        assert_eq!(run.after_records(&records.0, &tasks(&["t"])), None);
        assert!(
            a_ok.exists(),
            "unreadable {unreadable}: pruned while its queued copy is listed"
        );
        drop(held);
        posts.lock().unwrap().clear();
        run.sender().unwrap();
        let body =
            &a_bytes[a_bytes.iter().position(|&b| b == b'\n').unwrap() + 1..a_bytes.len() - 1];
        assert!(
            !case_bodies(&posts).iter().any(|b| b == body),
            "unreadable {unreadable}: an acknowledged message was sent again"
        );
        assert!(a_ok.exists() && !a.exists(), "{:?}", d.kept());
    }
}

// R45 (F47-2): a `410` whose C7 finds another key has its clause.
#[test]
fn r45_a_410_whose_c7_does_nothing_has_its_clause() {
    let d = Scratch::new("410-nothing");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let name = d.put_message(1, &message(1, &[1]), 0, false).to_hex();
    let path = d.0.clone();
    let (t, posts) = tools(move |_, _| {
        std::fs::write(
            path.join("arena.key"),
            encode_key_file(&seed(2), INTAKE).unwrap(),
        )
        .unwrap();
        status(410)
    });
    let said = Run::with(true, INTAKE, d.home(), t).sender();
    assert_eq!(posts.lock().unwrap().len(), 1);
    let said = said.expect("no line for the hub's 410");
    assert!(
        said.starts_with(&format!("arena votes: {name} at {INTAKE}: HTTP 410, ")),
        "{said}"
    );
}

// R45 (F47-3): a refusal whose due time could not be rewritten keeps its clause beside a later `410`.
#[test]
fn r45_a_refusal_keeps_its_clause_beside_a_later_410() {
    let d = Scratch::new("403-then-410");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    d.put_message(1, &message(1, &[1]), 1, false);
    d.put_message(1, &message(2, &[1]), 2, false);
    let (home, _) = failing(&d, Op::Write, When::Before);
    let n = AtomicUsize::new(0);
    let (t, _) = tools(move |_, body| {
        if signer(body).1 {
            no_answer()
        } else if n.fetch_add(1, Ordering::SeqCst) == 0 {
            status(403)
        } else {
            status(410)
        }
    });
    let said = Run::with(true, INTAKE, home, t).sender().unwrap();
    assert!(said.contains("HTTP 403"), "{said}");
    assert!(said.contains("HTTP 410"), "{said}");
}

// R45 (F04-7, F47-2, F47-3): the run's one line holds one clause per answer - for every answer of
// section 7's table, after it a confirmed one, with and without a failure planted in the file step.
#[test]
fn r45_every_answer_has_its_clause() {
    let answers: Vec<(&str, Option<Reply>)> = vec![
        ("confirmed", None),
        ("400", Some(status(400))),
        ("401", Some(status(401))),
        ("403", Some(status(403))),
        ("413", Some(status(413))),
        ("409", Some(status(409))),
        ("404", Some(status(404))),
        (
            "429",
            Some(Reply {
                status: Some(429),
                retry_after: Some(b"60".to_vec()),
                ..Default::default()
            }),
        ),
        ("500", Some(status(500))),
        ("503", Some(status(503))),
        ("200 not confirmed", Some(status(200))),
        ("no answer", Some(no_answer())),
        ("410", Some(status(410))),
    ];
    let planted = [
        None,
        Some(Op::Write),
        Some(Op::Rename),
        Some(Op::RemoveFile),
    ];
    for (what, first) in &answers {
        for op in planted {
            let d = Scratch::new("clauses");
            d.put_key(KeyFileName::Active, 1, INTAKE);
            let (m1, m2) = (message(1, &[1]), message(2, &[1]));
            d.put_message(1, &m1, 1, false);
            d.put_message(1, &m2, 2, false);
            let names: Vec<(Vec<u8>, String)> = [m1, m2]
                .into_iter()
                .map(|m| {
                    let s = key(1).sign(&Payload::Case(m));
                    (s.body, s.name.to_hex())
                })
                .collect();
            let home = match op {
                Some(op) => failing(&d, op, When::Before).0,
                None => d.home(),
            };
            let (mut t, posts, hub) = hub();
            let (answer, log) = (first.clone(), posts.clone());
            let n = AtomicUsize::new(0);
            t.post = Box::new(move |intake, body, left| {
                log.lock()
                    .unwrap()
                    .push((intake.into(), body.to_vec(), left));
                match (&answer, n.fetch_add(1, Ordering::SeqCst)) {
                    (Some(r), 0) => r.clone(),
                    _ => from_hub(&hub.lock().unwrap().answer(body)),
                }
            });
            let said = Run::with(true, INTAKE, home, t)
                .sender()
                .unwrap_or_default();
            let sent = case_bodies(&posts);
            let at = format!("{what}, {op:?}: {said}");
            assert!(!sent.is_empty(), "{at}");
            for body in &sent {
                let name = &names.iter().find(|(b, _)| b == body).unwrap().1;
                assert_eq!(said.matches(name.as_str()).count(), 1, "{at}");
            }
            let clauses = names
                .iter()
                .filter(|(_, n)| said.contains(n.as_str()))
                .count();
            assert_eq!(clauses, sent.len(), "{at}");
            match first {
                Some(r) => assert!(said.contains(&r.heard().to_string()), "{at}"),
                None => assert!(said.contains("HTTP 200, confirmed; "), "{at}"),
            }
        }
    }
}

// R46 (F47-9): a refusal before a `410` says what was received and done, nothing of a retry.
#[test]
fn r46_a_refusal_before_a_410_promises_no_retry() {
    let d = Scratch::new("refusal-410-forget");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    d.put_message(1, &message(1, &[1]), 1, false);
    d.put_message(1, &message(2, &[1]), 2, false);
    let (mut t, _, hub) = hub();
    let n = AtomicUsize::new(0);
    t.post = Box::new(move |_, body, _| {
        if signer(body).1 {
            return from_hub(&hub.lock().unwrap().answer(body));
        }
        status(if n.fetch_add(1, Ordering::SeqCst) == 0 {
            413
        } else {
            410
        })
    });
    let said = Run::with(true, INTAKE, d.home(), t).sender().unwrap();
    assert!(said.contains("HTTP 413"), "{said}");
    assert!(!said.contains("tried again"), "{said}");
    assert!(!d.folder(1).exists(), "{:?}", d.kept());
}

// R46 (F02-5 (a), (c)): a sender's words are of what it received, did and read.
#[test]
fn r46_the_senders_words_are_of_what_it_received_and_did() {
    let d = Scratch::new("words-retiring");
    d.put_key(KeyFileName::Retiring, 1, INTAKE);
    let (t, _) = tools(|_, _| no_answer());
    let said = Run::with(true, INTAKE, d.home(), t).sender().unwrap();
    assert!(
        !said.contains("tries again") && !said.contains("later run"),
        "{said}"
    );
    assert!(said.contains("no answer (a test)"), "{said}");

    let d = Scratch::new("words-lost");
    d.put_message(2, &message(1, &[1]), 0, false);
    let (t, _) = tools(|_, _| no_answer());
    let said = Run::with(true, INTAKE, d.home(), t).sender().unwrap();
    assert!(!said.contains("stays at the hub"), "{said}");
    assert!(!d.folder(2).exists());
}

// R46 (F47-7, F02-9): C4's words are of what it received, did and read under its lock.
#[test]
fn r46_c4_says_what_it_received_did_and_read() {
    let d = Scratch::new("c4-words");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let (t, _) = tools(|_, _| no_answer());
    let out = forget(&d.home(), &t);
    let said = out.lines.join("\n");
    assert!(!out.done, "{said}");
    assert!(
        !said.contains("later c3 consult") && !said.contains("no run that starts now"),
        "{said}"
    );
    assert!(said.ends_with(", not confirmed"), "{said}");

    let d = Scratch::new("c4-lost");
    d.put_message(2, &message(1, &[1]), 0, false);
    let (t, _) = tools(|_, _| no_answer());
    let out = forget(&d.home(), &t);
    let said = out.lines.join("\n");
    assert!(out.done, "{said}");
    assert!(!said.contains("later c3 consult"), "{said}");
    assert!(said.contains("1 file(s) under "), "{said}");
}

// ------------------------------------------------------------------ C6, the GitHub commands (R48-R58)

const PAGE: &str = "http://127.0.0.1:9/F/arena";
const NO_ADDRESS: &str = "arena votes:   page: the hub named no address this C3 prints\narena votes:   on the hub's page, signed in with the GitHub account these votes shall count for, type the code.";
const ALLOWED: RunFacts = RunFacts {
    build_on: true,
    telemetry_on: true,
    notice_level: Some(2),
    context: RunContext::Run,
};

/// `c3 arena --confirm-github` or `--forget-github`: whether it ended zero, and what it said.
fn github(
    confirm: bool,
    home: &Home,
    tools: &Tools,
    facts: &RunFacts,
    intake: &str,
) -> (bool, Vec<String>) {
    let mut said = Said::default();
    let command = if confirm {
        confirm_github
    } else {
        forget_github
    };
    let zero = command(home, tools, facts, intake, &mut said);
    said.end();
    let lines = (said.lines.iter())
        .map(|l| l.strip_prefix("arena votes: ").unwrap_or(l).to_string())
        .collect();
    (zero, lines)
}

/// A GitHub request's kind, its name, and the nonce in it (empty: `unlink`, and a `forget`).
fn github_payload(body: &[u8]) -> (&'static str, Name, String) {
    let (_, payload) = asked(body).expect("a body the hub takes");
    let name = c3_votes::message_name(&payload.encode());
    match payload {
        Payload::Link(n) => ("link", name, n.to_hex()),
        Payload::LinkStatus(n) => ("link_status", name, n.to_hex()),
        Payload::Unlink => ("unlink", name, String::new()),
        Payload::Forget => ("forget", name, String::new()),
        Payload::Case(_) => panic!("a GitHub command sends no case message"),
    }
}

/// What was sent: each request's intake, signer and kind.
fn github_sent(posts: &Posts) -> Vec<(String, VoterId, &'static str)> {
    (posts.lock().unwrap().iter())
        .map(|(intake, body, left)| {
            assert_eq!(*left, Duration::from_secs(8));
            let voter = asked(body).unwrap().0;
            (intake.clone(), voter, github_payload(body).0)
        })
        .collect()
}

fn ok(a: c3_votes::Answer) -> Reply {
    from_hub(&a)
}

/// Random bytes that differ from call to call: ones, twos, ...
fn counting(t: &mut Tools) {
    let n = AtomicUsize::new(1);
    t.random = Box::new(move |b| {
        b.fill(n.fetch_add(1, Ordering::SeqCst) as u8);
        Ok(())
    });
}

/// `then(n)` after the `n`-th wait, counted from 1.
fn after_wait(t: &mut Tools, then: impl Fn(usize) + Send + Sync + 'static) {
    let waited = std::mem::replace(&mut t.wait, Box::new(|_| ()));
    let n = AtomicUsize::new(0);
    t.wait = Box::new(move |d| {
        assert_eq!(d, Duration::from_secs(5));
        waited(d);
        then(n.fetch_add(1, Ordering::SeqCst) + 1);
    });
}

const HINTS: [&str; 3] = [
    "hint: the hub keeps a keyed hash of that account's id with this key until c3 arena --forget-github or c3 arena --forget",
    "hint: whoever types the code while it is good links their own GitHub account: give it to nobody",
    "hint: C3 asks every 5 s for up to ten minutes; ending the command does not end the attempt",
];
const CONFIRM_AGAIN: &str = "hint: c3 arena --confirm-github asks again";
const UNLINK_AGAIN: &str = "hint: c3 arena --forget-github asks again";

// R49, R50: every reason through both commands; nothing is sent and no key is made.
#[test]
fn a_refused_github_command_says_why_and_does_nothing() {
    let but = |spoil: fn(&mut RunFacts)| {
        let mut f = ALLOWED;
        spoil(&mut f);
        f
    };
    type Put = fn(&Scratch);
    let none: Put = |_| ();
    let active: Put = |d| {
        d.put_key(KeyFileName::Active, 1, INTAKE);
    };
    let retiring: Put = |d| {
        d.put_key(KeyFileName::Retiring, 1, INTAKE);
        d.put_key(KeyFileName::Active, 2, INTAKE);
    };
    let no_key: Put = |d| std::fs::write(d.0.join("arena.key"), "no key\n").unwrap();
    // the retiring file decides, and it holds no key: reason 6 names it, a usable key beside it or not
    let no_retiring_key: Put = |d| {
        std::fs::write(d.0.join("arena.key.retiring"), "no key\n").unwrap();
        d.put_key(KeyFileName::Active, 1, INTAKE);
    };
    let off = but(|f| f.telemetry_on = false);
    let all_off = RunFacts {
        build_on: false,
        telemetry_on: false,
        notice_level: None,
        context: RunContext::Child,
    };
    let finish = Some("c3 arena --forget finishes it");
    let on_its_way = "a deletion of this machine's votes is on its way";
    let not_shown = "the notice that names the votes was not shown here yet";
    let consult = Some("a c3 consult shows the notice");
    for (put, facts, intake, why, hint) in [
        (retiring, ALLOWED, INTAKE, on_its_way.to_string(), finish),
        (retiring, all_off, INTAKE, on_its_way.into(), finish),
        (active, all_off, INTAKE, "this build sends no votes".into(), None),
        (none, but(|f| f.context = RunContext::Child), INTAKE, "this is a child run of C3".into(), None),
        (active, but(|f| f.context = RunContext::ReviewerWorktree), INTAKE, "this run is in a reviewer's worktree".into(), None),
        (active, but(|f| f.context = RunContext::Plugin), INTAKE, "this run goes under the plugin's spelling".into(), None),
        (none, off, INTAKE, "telemetry is off".into(), Some("c3 arena --forget deletes the votes and the GitHub link also while telemetry is off")),
        (none, but(|f| f.notice_level = None), INTAKE, not_shown.into(), consult),
        (active, but(|f| f.notice_level = Some(1)), INTAKE, not_shown.into(), consult),
        (no_key, ALLOWED, INTAKE, "the key file cannot be used ({key} holds no key, or cannot be read now)".into(), None),
        (no_retiring_key, ALLOWED, INTAKE, "the key file cannot be used ({retiring} holds no key, or cannot be read now)".into(), None),
        (active, ALLOWED, OTHER, format!("the key here is for {INTAKE}, this run for {OTHER}"), None),
        (active, ALLOWED, "", format!("the key here is for {INTAKE}, this run for none"), None),
        (none, ALLOWED, "", "no key could be made (there is no usable intake address to make a key for)".into(), None),
    ] {
        for confirm in [true, false] {
            let d = Scratch::new("gh-refused");
            put(&d);
            let before = d.kept();
            let (t, posts) = tools(|_, _| no_answer());
            let (zero, lines) = github(confirm, &d.home(), &t, &facts, intake);
            assert!(!zero, "{why}");
            let why = why.replace("{key}", &d.0.join("arena.key").display().to_string());
            let retiring = d.0.join("arena.key.retiring").display().to_string();
            let why = why.replace("{retiring}", &retiring);
            let mut want = vec![format!("refused: {why}; no GitHub request was sent.")];
            want.extend(hint.map(|h| format!("hint: {h}")));
            assert_eq!(lines, want);
            assert_eq!(d.kept(), before, "{why}");
            assert!(posts.lock().unwrap().is_empty(), "{why}");
        }
    }
}

// R49 (8), K25: a `make` that failed, and a system that gives no random bytes for the nonce.
#[test]
fn without_a_key_or_a_nonce_nothing_is_sent() {
    for confirm in [true, false] {
        for when in WHENS {
            let d = Scratch::new("gh-make");
            let (home, armed) = failing(&d, Op::Write, when);
            let (t, posts) = tools(|_, _| no_answer());
            let (zero, lines) = github(confirm, &home, &t, &ALLOWED, INTAKE);
            assert!(!zero && !*armed.lock().unwrap());
            let start = "refused: no key could be made (";
            let end = " could not be written (planted)); no GitHub request was sent.";
            assert!(
                lines[0].starts_with(start) && lines[0].ends_with(end),
                "{lines:?}"
            );
            assert_eq!(lines.len(), 1);
            assert!(d.kept().is_empty(), "{:?}", d.kept());
            assert!(posts.lock().unwrap().is_empty());
        }
    }
    let d = Scratch::new("gh-nonce");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let (mut t, posts) = tools(|_, _| no_answer());
    t.random = Box::new(|_| Err("a test".into()));
    let (zero, lines) = github(true, &d.home(), &t, &ALLOWED, INTAKE);
    let why = "refused: no nonce could be made (a test); no GitHub request was sent.";
    assert_eq!((zero, lines), (false, vec![why.to_string()]));
    assert!(posts.lock().unwrap().is_empty());
}

// C6, R50: with no key an allowed run makes one and sends, signed with it, to its intake.
#[test]
fn an_allowed_github_command_makes_the_key_it_needs() {
    for (confirm, kind) in [(true, "link"), (false, "unlink")] {
        let d = Scratch::new("gh-new");
        let (mut t, posts, _) = hub();
        counting(&mut t);
        let (zero, lines) = github(confirm, &d.home(), &t, &ALLOWED, INTAKE);
        // this hub has no account secret: it offers no confirmation, and knows of no link
        assert_eq!(zero, !confirm, "{lines:?}");
        assert_eq!(
            github_sent(&posts),
            [(INTAKE.to_string(), key(1).voter(), kind)]
        );
        assert_eq!(d.kept(), BTreeSet::from(["arena.key".to_string()]));
    }
}

/// The in-memory hub with a page for the codes, before a home with the key of `1`.
fn github_hub(tag: &str) -> (Scratch, Tools, Posts, Arc<Mutex<MemHub>>) {
    let d = Scratch::new(tag);
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let (mut t, posts, hub) = hub();
    counting(&mut t);
    hub.lock().unwrap().page = Some(PAGE.into());
    (d, t, posts, hub)
}

// Note g, R51, R54: a life - the code, two questions while it is pending, the confirmation; a second
// `link` hears `409`; the link is removed; a new attempt that is unlinked meanwhile is gone.
#[test]
fn a_github_link_from_the_code_to_the_end() {
    let (d, mut t, posts, hub) = github_hub("gh-life");
    let me = key(1).voter();
    let at_page = hub.clone();
    let clock = clock(&mut t);
    after_wait(&mut t, move |n| {
        if n == 3 {
            let code = Code::from_bits(0).written().to_lowercase();
            assert!(at_page.lock().unwrap().typed(&code, [9; 32]));
        }
    });
    let before = d.kept();
    let (zero, lines) = github(true, &d.home(), &t, &ALLOWED, INTAKE);
    assert!(zero, "{lines:?}");
    let bodies: Vec<Vec<u8>> = (posts.lock().unwrap().iter())
        .map(|p| p.1.clone())
        .collect();
    let sent = |i: usize| github_payload(&bodies[i]);
    assert_eq!(
        lines,
        [
            format!("link {} at {INTAKE}: HTTP 200, confirmed.\narena votes:   code: 2222-2222   (good for 600 s)\narena votes:   page: {PAGE}\narena votes:   open the page, sign in there with the GitHub account these votes shall count for, and type the code.", sent(0).1.to_hex()),
            HINTS[0].into(),
            HINTS[1].into(),
            HINTS[2].into(),
            format!("link_status at {INTAKE}: HTTP 200: confirmed - the votes of this key now count for that GitHub account."),
        ]
    );
    let kinds: Vec<_> = github_sent(&posts).into_iter().map(|s| s.2).collect();
    assert_eq!(kinds, ["link", "link_status", "link_status", "link_status"]);
    assert!(
        (1..4).all(|i| sent(i).2 == sent(0).2),
        "one nonce an attempt"
    );
    assert_eq!(*clock.lock().unwrap(), Duration::from_secs(15));
    let account = |hub: &Mutex<MemHub>| hub.lock().unwrap().account(&me).cloned();
    assert!(matches!(
        account(&hub),
        Some(c3_votes::Account::Confirmed { .. })
    ));

    let (zero, lines) = github(true, &d.home(), &t, &ALLOWED, INTAKE);
    let last = posts.lock().unwrap().last().unwrap().1.clone();
    let (kind, name, nonce) = github_payload(&last);
    assert_eq!((zero, kind), (true, "link"));
    assert_ne!(nonce, sent(0).2, "a new nonce for each run (K25)");
    let name = name.to_hex();
    let known = "HTTP 409: confirmed, this key is already confirmed.";
    assert_eq!(lines, [format!("link {name} at {INTAKE}: {known}")]);

    let (zero, lines) = github(false, &d.home(), &t, &ALLOWED, INTAKE);
    let name = key(1).sign(&Payload::Unlink).name.to_hex();
    assert!(zero);
    assert_eq!(
        lines,
        [
            format!("unlink {name} at {INTAKE}: HTTP 200, confirmed: the hub holds no GitHub link of this key."),
            "hint: the votes stay at the hub and count without GitHub; c3 arena --forget deletes them".into(),
        ]
    );
    assert_eq!(account(&hub), Some(c3_votes::Account::None));

    let unlinks = hub.clone();
    after_wait(&mut t, move |n| {
        if n == 2 {
            let none = c3_votes::Account::None;
            let live = c3_votes::Voter::Live { account: none };
            unlinks.lock().unwrap().voters.insert(me, live);
        }
    });
    let (zero, lines) = github(true, &d.home(), &t, &ALLOWED, INTAKE);
    assert!(!zero);
    assert_eq!(
        lines[4..],
        [
            format!("link_status at {INTAKE}: HTTP 200: gone - the attempt was replaced, unlinked or ran out."),
            CONFIRM_AGAIN.into(),
        ]
    );
    assert_eq!(d.kept(), before, "nothing of an attempt is stored");
}

/// Tools before a hub that confirms every `link` and answers the `n`-th question (from 1) with `poll`;
/// what `poll` adds to the clock is the time its answer took.
fn polled(
    poll: impl Fn(usize, &Name, &mut Duration) -> Reply + Send + Sync + 'static,
) -> (Tools, Posts) {
    let shared: Arc<Mutex<Option<Arc<Mutex<Duration>>>>> = Arc::default();
    let (given, n) = (shared.clone(), AtomicUsize::new(0));
    let (mut t, posts) = tools(move |_, body| match github_payload(body) {
        ("link", name, _) => ok(c3_votes::Answer::link(
            &name,
            &Code::from_bits(5),
            PAGE,
            600,
        )),
        ("link_status", name, _) => {
            let clock = given.lock().unwrap().clone().unwrap();
            let mut now = clock.lock().unwrap();
            poll(n.fetch_add(1, Ordering::SeqCst) + 1, &name, &mut now)
        }
        (kind, ..) => panic!("{kind}"),
    });
    *shared.lock().unwrap() = Some(clock(&mut t));
    (t, posts)
}

fn state(name: &Name, state: c3_votes::LinkState) -> Reply {
    ok(c3_votes::Answer::link_status(name, state))
}

// R51: ten minutes without an end; the time is looked at before a question alone, on the clock.
#[test]
fn the_waiting_ends_after_ten_minutes() {
    use c3_votes::LinkState::{Confirmed, Pending};
    let walk = |t: &Tools| {
        let d = Scratch::new("gh-wait");
        d.put_key(KeyFileName::Active, 1, INTAKE);
        let (zero, lines) = github(true, &d.home(), t, &ALLOWED, INTAKE);
        (zero, lines[4..].to_vec())
    };
    let ended = |asked: usize, last: &str| {
        let line = format!(
            "not confirmed within ten minutes; {asked} question(s) asked, the last: {last}."
        );
        (false, vec![line, CONFIRM_AGAIN.to_string()])
    };

    let (t, posts) = polled(|_, name, _| state(name, Pending));
    assert_eq!(walk(&t), ended(119, "HTTP 200"));
    assert_eq!(posts.lock().unwrap().len(), 120);

    // each question costs its whole bound: asked at 5, 18, ... 590
    let (t, _) = polled(|_, _, now| {
        *now += Duration::from_secs(8);
        no_answer()
    });
    assert_eq!(walk(&t), ended(46, "no answer (a test)"));

    // the machine slept through the first wait
    let (mut t, posts) = polled(|_, name, _| state(name, Pending));
    let clock = clock(&mut t);
    after_wait(&mut t, move |_| {
        *clock.lock().unwrap() += Duration::from_secs(600)
    });
    assert_eq!(walk(&t), ended(0, "none"));
    assert_eq!(posts.lock().unwrap().len(), 1);

    // a confirmation that comes after the ten minutes to a question asked before them
    let (t, _) = polled(|n, name, now| {
        if n < 119 {
            return state(name, Pending);
        }
        *now += Duration::from_secs(8);
        state(name, Confirmed)
    });
    let (zero, lines) = walk(&t);
    assert!(zero && lines[0].contains(": confirmed - "), "{lines:?}");
}

// Section 7, R51: what is no end of the waiting is asked again; a refusal for good ends it.
#[test]
fn a_question_that_is_not_answered_is_asked_again() {
    let (t, posts) = polled(|n, name, _| match n {
        1 => status(429),
        2 => status(500),
        3 => no_answer(),
        4 => status(200),
        5 => status(404),
        6 => status(409),
        7 => state(&Name([1; 32]), c3_votes::LinkState::Confirmed),
        8 => state(name, c3_votes::LinkState::Pending),
        _ => status(403),
    });
    let d = Scratch::new("gh-again");
    d.put_key(KeyFileName::Active, 1, INTAKE);
    let (zero, lines) = github(true, &d.home(), &t, &ALLOWED, INTAKE);
    assert!(!zero);
    let refused = format!("link_status at {INTAKE}: HTTP 403, refused for good.");
    assert_eq!(lines[4..], [refused, CONFIRM_AGAIN.to_string()]);
    assert_eq!(posts.lock().unwrap().len(), 10);
}

// Section 7, R54: every other answer to `link` and `unlink` ends the command, with its words.
#[test]
fn an_answer_that_ends_a_github_command() {
    let after = |v: &str| Reply {
        retry_after: Some(v.as_bytes().to_vec()),
        ..status(429)
    };
    let mut cases: Vec<(Reply, &str, &str, &str)> = vec![
        (
            status(409),
            "HTTP 409",
            "this key is already confirmed",
            "not confirmed",
        ),
        (
            status(404),
            "HTTP 404",
            "this intake offers no GitHub confirmation",
            "not confirmed",
        ),
        (
            after("60"),
            "HTTP 429",
            "try later, in 60 s",
            "try later, in 60 s",
        ),
        (
            after(" 3600"),
            "HTTP 429",
            "try later, in 3600 s",
            "try later, in 3600 s",
        ),
        (after("tomorrow"), "HTTP 429", "try later", "try later"),
        (status(429), "HTTP 429", "try later", "try later"),
        (
            no_answer(),
            "no answer (a test)",
            "not confirmed",
            "not confirmed",
        ),
        (status(200), "HTTP 200", "not confirmed", "not confirmed"),
        (status(503), "HTTP 503", "not confirmed", "not confirmed"),
    ];
    for (s, heard) in [
        (400, "HTTP 400"),
        (401, "HTTP 401"),
        (403, "HTTP 403"),
        (413, "HTTP 413"),
    ] {
        cases.push((status(s), heard, "refused for good", "refused for good"));
    }
    for (reply, heard, link, unlink) in cases {
        for (confirm, kind, words, again) in [
            (true, "link", link, CONFIRM_AGAIN),
            (false, "unlink", unlink, UNLINK_AGAIN),
        ] {
            let d = Scratch::new("gh-end");
            d.put_key(KeyFileName::Active, 1, INTAKE);
            let before = d.kept();
            let r = reply.clone();
            let (t, posts) = tools(move |_, _| r.clone());
            let (zero, lines) = github(confirm, &d.home(), &t, &ALLOWED, INTAKE);
            let already = confirm && reply.status == Some(409);
            assert_eq!(zero, already, "{lines:?}");
            let body = posts.lock().unwrap()[0].1.clone();
            let name = github_payload(&body).1.to_hex();
            let mut want = vec![format!("{kind} {name} at {INTAKE}: {heard}, {words}.")];
            want.extend((!already).then(|| again.to_string()));
            assert_eq!(lines, want);
            assert_eq!(posts.lock().unwrap().len(), 1, "one POST");
            assert_eq!(d.kept(), before);
        }
    }
}

// Section 7, ruling R3: a `200` that names a code good for 0 s, or another message, confirms nothing.
#[test]
fn a_code_that_is_not_confirmed_is_not_said() {
    for spoil in ["expires_in", "ack"] {
        let d = Scratch::new("gh-spoilt");
        d.put_key(KeyFileName::Active, 1, INTAKE);
        let (t, posts) = tools(move |_, body| {
            let name = github_payload(body).1;
            let (name, secs) = match spoil {
                "ack" => (Name([1; 32]), 600),
                _ => (name, 0),
            };
            ok(c3_votes::Answer::link(
                &name,
                &Code::from_bits(5),
                PAGE,
                secs,
            ))
        });
        let (zero, lines) = github(true, &d.home(), &t, &ALLOWED, INTAKE);
        assert!(!zero);
        assert!(
            lines[0].ends_with(": HTTP 200, not confirmed."),
            "{lines:?}"
        );
        assert_eq!(lines[1..], [CONFIRM_AGAIN.to_string()]);
        assert!(!lines[0].contains(&Code::from_bits(5).written()));
        assert_eq!(posts.lock().unwrap().len(), 1);
    }
}

// C7, R54: a `410` to any of the three retires the key and deletes with it; nonzero whatever C7 did.
#[test]
fn a_410_to_a_github_request_retires_the_key() {
    for kind in ["link", "link_status", "unlink"] {
        for forgets in [true, false] {
            let (d, mut t, posts, hub) = github_hub("gh-410");
            let me = key(1).voter();
            let gone = hub.clone();
            let retire = move || {
                let mut hub = gone.lock().unwrap();
                hub.voters.insert(me, c3_votes::Voter::Retired);
            };
            if kind == "link_status" {
                after_wait(&mut t, move |n| {
                    if n == 2 {
                        retire();
                    }
                });
            } else {
                retire();
            }
            if !forgets {
                let post = std::mem::replace(&mut t.post, Box::new(|_, _, _| no_answer()));
                t.post = Box::new(move |intake, body, left| {
                    let reply = post(intake, body, left);
                    match github_payload(body).0 {
                        "forget" => no_answer(),
                        _ => reply,
                    }
                });
            }
            let (zero, lines) = github(kind != "unlink", &d.home(), &t, &ALLOWED, INTAKE);
            assert!(!zero, "{lines:?}");
            let sent = github_sent(&posts);
            assert!(sent.iter().all(|s| s.0 == INTAKE && s.1 == me));
            let kinds: Vec<_> = sent.iter().map(|s| s.2).collect();
            assert_eq!(kinds[kinds.len() - 2..], [kind, "forget"]);
            let lines = if kind == "link_status" {
                &lines[4..]
            } else {
                &lines[..]
            };
            assert!(lines[0].starts_with(kind), "{lines:?}");
            let retired = ": HTTP 410: retired; the key that signed it was retired here.";
            assert!(lines[0].ends_with(retired), "{lines:?}");
            assert!(lines[1].starts_with("forget "), "{lines:?}");
            assert_eq!(lines.len(), 3);
            if forgets {
                assert!(lines[2].starts_with("hint: the nightly backups"));
                assert!(d.kept().is_empty(), "{:?}", d.kept());
            } else {
                assert_eq!(lines[2], "hint: c3 arena --forget asks again");
                let left = BTreeSet::from(["arena.key.retiring".to_string()]);
                assert_eq!(d.kept(), left);
            }
        }
    }
}

// C7: the key was forgotten and replaced while the command waited: the new one is not touched.
#[test]
fn a_410_for_a_key_that_is_not_here_any_more() {
    let (d, mut t, posts, hub) = github_hub("gh-other");
    let (dir, gone) = (d.0.clone(), hub.clone());
    after_wait(&mut t, move |_| {
        let mut hub = gone.lock().unwrap();
        hub.voters.insert(key(1).voter(), c3_votes::Voter::Retired);
        let new = encode_key_file(&seed(7), INTAKE).unwrap();
        std::fs::write(dir.join("arena.key"), new).unwrap();
    });
    let (zero, lines) = github(true, &d.home(), &t, &ALLOWED, INTAKE);
    assert!(!zero);
    let line = format!("link_status at {INTAKE}: HTTP 410: retired; the key that signed it was not the one here any more.");
    assert_eq!(lines[4..], [line]);
    assert_eq!(posts.lock().unwrap().len(), 2);
    assert!(
        d.home().read_keys().view
            == KeyView::Active(KeyRef {
                voter: key(7).voter(),
                intake: INTAKE.into()
            })
    );
}

// R52, K27: an address that is not the hub's own page is not printed, and the command goes on.
#[test]
fn a_strange_address_is_not_printed() {
    const PUBLIC: &str = "https://hub.example/T";
    let long = format!("https://hub.example/{}", "a".repeat(280));
    for (intake, url) in [
        (PUBLIC, "https://evil.example/F/arena"),
        (PUBLIC, "https://hub.example/\u{1b}[2J\u{7}"),
        (PUBLIC, "https://hub.example/a\nb"),
        (PUBLIC, long.as_str()),
        (PUBLIC, "http://hub.example/F/arena"),
        (INTAKE, "http://evil.example/F/arena"),
        (INTAKE, ""),
    ] {
        let d = Scratch::new("gh-url");
        d.put_key(KeyFileName::Active, 1, intake);
        let page = url.to_string();
        let (t, posts) = tools(move |_, body| match github_payload(body) {
            ("link", name, _) => ok(c3_votes::Answer::link(
                &name,
                &Code::from_bits(5),
                &page,
                42,
            )),
            (_, name, _) => state(&name, c3_votes::LinkState::Confirmed),
        });
        let (zero, lines) = github(true, &d.home(), &t, &ALLOWED, intake);
        assert!(zero, "{lines:?}");
        let end = format!(
            ", confirmed.\narena votes:   code: {}   (good for 42 s)\n{NO_ADDRESS}",
            Code::from_bits(5).written()
        );
        assert!(lines[0].ends_with(&end), "{lines:?}");
        assert!(url.is_empty() || !lines.concat().contains(url), "{lines:?}");
        assert_eq!(lines.len(), 5);
        assert_eq!(posts.lock().unwrap().len(), 2);
    }
}

// G1: no test of this crate is allowed by the machine it runs on.
#[test]
fn the_facts_of_a_unit_test_allow_nothing() {
    use c3_votes_client::rows::{not_allowed, NotAllowed};
    assert_eq!(not_allowed(&facts(Some(true))), Some(NotAllowed::BuildOff));
}
