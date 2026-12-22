//! The steps of a deletion (`.collab/votes-b/deletion.md`, sections 4 to 6): every plan and the flush, each
//! in its own scratch home against its own loopback intake, cut at every write and removal; after each cut
//! the properties of section 6 on the files, then the commands that must end it (H).

use std::cell::Cell;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::complaint::{Disk, REFS_FILE};
use super::deletion::{Command, Phase, Plan, RecordSlot, Refs, Request, Salt};
use super::lines::Said;
use super::spool::{replace_by, FORGET_PENDING, SPOOL_FILE};
use super::{read_record, read_view, Deletion, FlushHooks, Hub, Spool};

/// What the intake does with a DELETE.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mood {
    /// It confirms a reference it holds and answers unknown to any other.
    Fair,
    /// 503, nothing deleted.
    Refuses,
    /// It deletes as a fair one, and its answer is lost.
    AnswerLost,
}

/// One instance's complaints at an intake, and every DELETE it got.
struct Intake {
    mood: Mood,
    held: Vec<String>,
    asked: Vec<(String, String)>,
    /// (E) A DELETE that came without the record of it on disk.
    unrecorded: Vec<String>,
}

type Shared = Arc<Mutex<Intake>>;

fn intake(dir: &Path, mood: Mood, held: &[&str]) -> (Hub, Shared) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let hub = Hub {
        base: format!("http://{}/T", listener.local_addr().unwrap()),
        source: "test".into(),
        error: String::new(),
    };
    let state = Arc::new(Mutex::new(Intake {
        mood,
        held: held.iter().map(|r| r.to_string()).collect(),
        asked: Vec::new(),
        unrecorded: Vec::new(),
    }));
    let (shared, dir) = (state.clone(), dir.to_path_buf());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { return };
            let mut head = BufReader::new(s.try_clone().unwrap());
            let mut first = String::new();
            let _ = head.read_line(&mut first);
            let mut line = String::new();
            while head.read_line(&mut line).unwrap_or(0) > 0 && line != "\r\n" {
                line.clear();
            }
            let Some((instance, reference)) = (first.split_whitespace().nth(1))
                .and_then(|p| p.strip_prefix("/T/v2/instances/"))
                .and_then(|p| p.split_once("?public_ref="))
            else {
                continue;
            };
            let mut at = shared.lock().unwrap();
            at.asked.push((instance.into(), reference.into()));
            let recorded = matches!(read_record(&dir), RecordSlot::Is(r)
                if r.phase == Phase::Pending && r.instance_id == instance && r.public_ref == reference);
            if !recorded {
                at.unrecorded.push(first.clone());
            }
            let known = at.held.iter().any(|h| h == reference);
            if known && at.mood != Mood::Refuses {
                at.held.clear();
            }
            let (code, body) = match (at.mood, known) {
                (Mood::AnswerLost, _) => continue,
                (Mood::Refuses, _) => (503, r#"{"ok":false,"error":"maintenance"}"#),
                (Mood::Fair, true) => (200, r#"{"ok":true,"deleted":3}"#),
                (Mood::Fair, false) => (404, r#"{"ok":false,"error":"unknown public_ref"}"#),
            };
            let _ = write!(
                s,
                "HTTP/1.1 {code} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (hub, state)
}

/// Where a run is cut.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Cut {
    /// The k-th write or removal fails, and every later one; a write inside it, its bytes written (F55-2).
    Fails(usize),
    /// The process dies right before it.
    DiesBefore(usize),
    /// The process dies right after it.
    DiesAfter(usize),
}

/// The process died.
struct Died;

struct Cutter {
    cut: Option<Cut>,
    steps: Cell<usize>,
}

impl Cutter {
    fn step(&self, act: impl FnOnce() -> std::io::Result<()>) -> std::io::Result<()> {
        self.steps.set(self.steps.get() + 1);
        let now = self.steps.get();
        let die = || -> ! { std::panic::resume_unwind(Box::new(Died)) };
        match self.cut {
            Some(Cut::Fails(k)) if now >= k => return Err(std::io::Error::other("cut")),
            Some(Cut::DiesBefore(k)) if now == k => die(),
            _ => {}
        }
        let did = act();
        if self.cut == Some(Cut::DiesAfter(now)) {
            die()
        }
        did
    }
}

impl Disk for Cutter {
    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        if matches!(self.cut, Some(Cut::Fails(k)) if self.steps.get() + 1 >= k) {
            self.steps.set(self.steps.get() + 1);
            return replace_by(path, bytes, &|_| Err(std::io::Error::other("cut")));
        }
        self.step(|| super::RealDisk.write(path, bytes))
    }
    fn remove(&self, path: &Path) -> std::io::Result<()> {
        self.step(|| super::RealDisk.remove(path))
    }
}

/// A home and an intake to run one request, or a flush (`None`), in.
struct Case {
    name: &'static str,
    /// The record: phase, reference, duty.
    record: Option<(Phase, &'static str, bool)>,
    stored: Option<&'static str>,
    request: Option<Request>,
    mood: Mood,
    held: &'static [&'static str],
    /// How it ends uncut.
    exit: i32,
}

fn ask(command: Command, typed: Option<&str>, local: bool) -> Option<Request> {
    Some(Request {
        command,
        typed: typed.map(str::to_string),
        local,
    })
}

/// "T-A" and "T-B" are references a complaint got; the intake holds those of `held`.
fn cases() -> Vec<Case> {
    use Command::{Forget, ForgetMe};
    use Phase::{Cleaning, Confirmed, Pending};
    let base = || Case {
        name: "",
        record: None,
        stored: Some("T-A"),
        request: ask(ForgetMe, None, false),
        mood: Mood::Fair,
        held: &["T-A"],
        exit: 0,
    };
    vec![
        Case {
            name: "finish: confirmed",
            record: Some((Confirmed, "T-A", true)),
            held: &[],
            ..base()
        },
        Case {
            name: "finish: cleaning, confirmed by the intake",
            record: Some((Cleaning, "T-A", true)),
            request: ask(Forget, None, false),
            held: &[],
            ..base()
        },
        Case {
            name: "finish: cleaning, no reference",
            record: Some((Cleaning, "", true)),
            request: ask(Forget, None, false),
            stored: None,
            held: &[],
            ..base()
        },
        Case {
            name: "remote: confirmed",
            ..base()
        },
        Case {
            name: "remote: confirmed, without duty",
            request: ask(Forget, Some("T-A"), false),
            ..base()
        },
        Case {
            name: "remote: a local-only cleanup meets a reference",
            record: Some((Cleaning, "", true)),
            ..base()
        },
        Case {
            name: "remote: refused",
            mood: Mood::Refuses,
            request: ask(ForgetMe, None, true),
            exit: 3,
            ..base()
        },
        Case {
            name: "remote: the answer lost",
            mood: Mood::AnswerLost,
            exit: 3,
            ..base()
        },
        Case {
            name: "remote: unknown, then confirmed",
            record: Some((Pending, "T-B", true)),
            ..base()
        },
        Case {
            name: "remote: unknown, then the answer lost",
            record: Some((Pending, "T-B", true)),
            request: ask(ForgetMe, None, true),
            mood: Mood::AnswerLost,
            exit: 3,
            ..base()
        },
        Case {
            name: "remote: unknown for all",
            record: Some((Pending, "T-B", false)),
            held: &[],
            exit: 3,
            ..base()
        },
        Case {
            name: "remote: unknown for all, the way out",
            record: Some((Pending, "T-B", false)),
            request: ask(ForgetMe, None, true),
            held: &[],
            exit: 3,
            ..base()
        },
        Case {
            name: "remote: unknown for all, one of them typed",
            request: ask(ForgetMe, Some("T-B"), true),
            held: &[],
            exit: 3,
            ..base()
        },
        Case {
            name: "local only",
            stored: None,
            request: ask(ForgetMe, None, true),
            ..base()
        },
        Case {
            name: "local only: the stored reference is not asked for",
            request: ask(Forget, None, true),
            ..base()
        },
        Case {
            name: "local only: the record of a pending deletion is kept",
            record: Some((Pending, "", false)),
            stored: None,
            request: ask(Forget, None, true),
            ..base()
        },
        Case {
            name: "the flush: confirmed",
            record: Some((Confirmed, "T-A", true)),
            request: None,
            held: &[],
            ..base()
        },
        Case {
            name: "the flush: a local-only cleanup",
            record: Some((Cleaning, "", true)),
            request: None,
            ..base()
        },
    ]
}

/// A scratch home, removed at the end.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Scratch {
        let dir = std::env::temp_dir().join(format!("c3-del-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const NOT_SPOOLED: &str = "telemetry-not-spooled-7-638000000000000000.ndjson";

/// The files of a deletion: R, S, P and the queued ones.
const FILES: [&str; 6] = [
    FORGET_PENDING,
    "salt",
    REFS_FILE,
    SPOOL_FILE,
    ".spool.ndjson.left.tmp",
    NOT_SPOOLED,
];

fn bytes(dir: &Path) -> Vec<Option<Vec<u8>>> {
    FILES.iter().map(|f| fs::read(dir.join(f)).ok()).collect()
}

/// Every name in the home but the locks'.
fn names(dir: &Path) -> Vec<String> {
    let mut all = super::notspooled::names_in(dir).unwrap();
    all.retain(|n| !n.ends_with(".lock"));
    all
}

/// Whether the local files (all but the record) are all there, and whether none is.
fn local(dir: &Path) -> (bool, bool) {
    let there = |f: &&str| dir.join(f).exists();
    (
        FILES[1..].iter().all(|f| there(f) || *f == REFS_FILE),
        !FILES[1..].iter().any(there),
    )
}

fn set_up(case: &Case, dir: &Path) -> String {
    let x = super::instance_id_in(dir);
    if let Some((phase, reference, duty)) = case.record {
        let record = serde_json::json!({
            "instance_id": x, "public_ref": reference, "since": "2026-12-20T10:00:00Z", "attempts": 1,
            "last_error": "", "phase": phase, "duty": duty
        });
        fs::write(dir.join(FORGET_PENDING), record.to_string()).unwrap();
    }
    if let Some(r) = case.stored {
        fs::write(dir.join(REFS_FILE), format!("{{\"public_ref\":\"{r}\"}}\n")).unwrap();
    }
    for queued in &FILES[3..] {
        fs::write(dir.join(queued), "{}\n").unwrap();
    }
    x
}

/// Run a case cut at `cut`: its exit (`None`: the process died; a flush has 0 or 1), what it said, and how
/// many steps it took.
fn run(case: &Case, dir: &Path, hub: &Hub, cut: Option<Cut>) -> (Option<i32>, String, usize) {
    let disk = Cutter {
        cut,
        steps: Cell::new(0),
    };
    let mut said = Said::default();
    let did = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match &case.request {
        Some(request) => Deletion::read(hub, dir, request.clone()).act(&disk, &mut said),
        None => {
            let hooks = FlushHooks {
                disk: Some(&disk),
                ..Default::default()
            };
            let r = Spool::new(dir, "http://unused.invalid/T")
                .flush_hooked(|b| panic!("sent beside a record: {b}"), &hooks)
                .unwrap();
            said.lines.push(r.skipped.clone());
            i32::from(!r.skipped.starts_with("removed here"))
        }
    }));
    let exit = match did {
        Ok(exit) => Some(exit),
        Err(why) if why.is::<Died>() => None,
        Err(why) => std::panic::resume_unwind(why),
    };
    (exit, said.lines.join("\n"), disk.steps.get())
}

/// One run of a case, and all that must hold after it; the steps it took.
fn check(case: &Case, cut: Option<Cut>) -> usize {
    let home = Scratch::new();
    let dir = home.0.as_path();
    let x = set_up(case, dir);
    let (hub, intake) = intake(dir, case.mood, case.held);
    let first = read_view(dir);
    let plan = match &case.request {
        Some(request) => super::deletion::plan(&first, request),
        None => Plan::Finish {
            instance: x.clone(),
            confirmed: false,
        },
    };
    let (before, named) = (bytes(dir), names(dir));
    let (exit, said, steps) = run(case, dir, &hub, cut);
    let what = format!("{}, {cut:?}: exit {exit:?}\n{said}", case.name);
    let after = bytes(dir);
    let record = match read_record(dir) {
        RecordSlot::Absent => None,
        RecordSlot::Is(r) => Some(r),
        RecordSlot::Unread(e) => panic!("{what}: {e:?}"),
    };
    let (all, none) = local(dir);
    let at = intake.lock().unwrap();
    let erased = at.held.is_empty();
    if cut.is_none() {
        assert_eq!(exit, Some(case.exit), "{what}");
    }
    // A
    if said.contains("refused: ") {
        assert_eq!((exit, &after), (Some(1), &before), "A {what}");
        assert_eq!(names(dir), named, "A {what}");
    }
    // T8: a run that lived leaves no cut copy of the record
    let copy = |n: &String| n.starts_with(&format!(".{FORGET_PENDING}."));
    if exit.is_some() {
        assert!(!names(dir).iter().any(copy), "T8 {what}");
    }
    // C, E: a DELETE names what the plan holds together, and its record is written
    let (references, duty, way_out) = match &plan {
        Plan::Remote {
            references,
            duty,
            way_out,
            ..
        } => (references.clone(), *duty, *way_out),
        _ => (Vec::new(), true, false),
    };
    for (instance, r) in &at.asked {
        assert!(*instance == x && references.contains(r), "C {what}");
    }
    assert!(at.unrecorded.is_empty(), "E {what}");
    // D: what allows the local files to go
    if after[1..] != before[1..] {
        let unknown = at.mood == Mood::Fair && at.asked.len() == references.len();
        let allowed = references.is_empty() || (erased && duty) || (way_out && unknown);
        assert!(allowed, "D {what}");
    }
    // E: a deletion that began keeps its record until all is gone
    let confirmed = erased && !case.held.is_empty() && duty;
    let began = record.as_ref().is_some_and(|r| r.cleanup_due()) || !all;
    if confirmed || began {
        assert!(record.is_some() || none, "E {what}");
    }
    if let Some(r) = &record {
        assert_eq!(r.instance_id, x, "E {what}");
        let written = !at.asked.is_empty() || r.phase != Phase::Pending;
        assert!(r.duty || !duty || !written, "E {what}");
    }
    // G: exit 0 - what was approved is done
    if exit == Some(0) {
        let kept = matches!(plan, Plan::LocalOnly { keep: true, .. });
        assert!(record.is_none() || kept, "G {what}");
        assert!(none || !duty, "G {what}");
        assert!(references.is_empty() || erased, "G {what}");
    }
    // I: a reference the intake holds is not lost here
    let known = [
        match &first.record {
            RecordSlot::Is(r) => r.reference(),
            _ => None,
        },
        match &first.refs {
            Refs::Newest(r) => Some(r.as_str()),
            _ => None,
        },
    ];
    let lives = |r: &str| at.held.iter().any(|h| h == r);
    if !references.is_empty() && known.into_iter().flatten().any(lives) {
        let now = read_view(dir);
        let in_record = record
            .as_ref()
            .and_then(|r| r.reference())
            .is_some_and(lives);
        let in_refs = matches!(&now.refs, Refs::Newest(r) if lives(r));
        assert!(in_record || in_refs, "I {what}");
    }
    drop(at);
    // no actor writes a pending record without a reference: only a hand, or a typed one, ends it
    if matches!(case.record, Some((Phase::Pending, "", _))) {
        return steps;
    }
    // H: with a fair intake and no fault, `forget-me` or `forget-me --local` ends without a record
    intake.lock().unwrap().mood = Mood::Fair;
    for local in [false, true] {
        let request = ask(Command::ForgetMe, None, local).unwrap();
        let mut said = Said::default();
        Deletion::read(&hub, dir, request).act(&super::RealDisk, &mut said);
        if matches!(read_record(dir), RecordSlot::Absent) {
            return steps;
        }
    }
    panic!("H {what}");
}

#[test]
fn a_deletion_cut_at_any_step_keeps_what_the_page_says() {
    for case in cases() {
        let steps = check(&case, None);
        assert!(steps > 0, "{}", case.name);
        for k in 1..=steps {
            for cut in [Cut::Fails(k), Cut::DiesBefore(k), Cut::DiesAfter(k)] {
                check(&case, Some(cut));
            }
        }
    }
}

// B, and row 3: beside the salt of another instance nothing is removed - not by a command, not by a flush.
#[test]
fn a_record_beside_another_instances_salt_removes_nothing() {
    for phase in [Phase::Pending, Phase::Confirmed, Phase::Cleaning] {
        let home = Scratch::new();
        let dir = home.0.as_path();
        let case = Case {
            record: Some((phase, "T-A", true)),
            ..cases().remove(0)
        };
        set_up(&case, dir);
        fs::write(dir.join("salt"), "another salt").unwrap();
        let (hub, intake) = intake(dir, Mood::Fair, &["T-A"]);
        let before = bytes(dir);
        for (command, local) in [
            (Command::ForgetMe, false),
            (Command::ForgetMe, true),
            (Command::Forget, true),
        ] {
            let mut said = Said::default();
            let deletion = Deletion::read(&hub, dir, ask(command, None, local).unwrap());
            assert_eq!(deletion.act(&super::RealDisk, &mut said), 1);
            assert!(said.lines[0].contains("the record names"), "{said:?}");
        }
        assert!(intake.lock().unwrap().asked.is_empty());
        assert_eq!(bytes(dir), before);
        // the flush of a command folds the files of gone producers, as this one: not beside a record (T7),
        // nor when the cleanup stops at a salt that cannot be read
        let spool = Spool::new(dir, "http://unused.invalid/T");
        let sent = |b: &str| panic!("sent beside a record: {b}");
        let flushed = |before: &[Option<Vec<u8>>]| {
            // the last one ends before it looks at the record
            let late = Spool::new(dir, "http://unused.invalid/T")
                .with_limits(Default::default(), Default::default());
            for r in [
                spool.flush_with(sent),
                spool.flush_recorded_with(sent),
                late.flush_recorded_with(sent),
            ] {
                let r = r.unwrap();
                assert!(!r.attempted, "{r:?}");
                assert_eq!(bytes(dir)[1..], before[1..], "{r:?}");
            }
        };
        flushed(&before);
        fs::remove_file(dir.join("salt")).unwrap();
        fs::create_dir(dir.join("salt")).unwrap();
        flushed(&bytes(dir));
    }
}

// T9: the machine's name goes with the salt; one that cannot be read is no other name.
#[test]
fn a_machine_without_a_readable_name_is_no_other_instance() {
    let home = Scratch::new();
    let dir = home.0.as_path();
    let x = super::instance_id_in(dir);
    assert_eq!(super::read_salt(dir), Salt::Names(x.clone()));
    let unread = super::read_salt_on(dir, || Err(std::io::Error::other("no name")));
    assert!(
        matches!(&unread, Salt::Unread(e) if e.contains("the machine's name")),
        "{unread:?}"
    );
    let another = super::read_salt_on(dir, || Ok("another".into()));
    assert!(matches!(another, Salt::Names(y) if y != x));
    #[cfg(windows)]
    let no_text = std::os::windows::ffi::OsStringExt::from_wide(&[0xd800]);
    #[cfg(unix)]
    let no_text = std::os::unix::ffi::OsStringExt::from_vec(vec![0xff]);
    assert!(super::named("HOSTNAME", Some(no_text)).is_err());
    assert_eq!(super::named("HOSTNAME", Some(" ".into())).unwrap(), None);
    assert_eq!(
        super::named("HOSTNAME", Some("a".into())).unwrap(),
        Some("a".into())
    );
    for name in ["COMPUTERNAME", "HOSTNAME"] {
        assert!(super::sender::is_sender_env_name(name, false), "{name}");
    }
}

// The cleanup's step 2: a folder that cannot be listed is not an empty one, and the second listing sees
// what came between; a producer that takes no lock may write there.
#[test]
fn a_list_that_failed_stops_the_cleanup() {
    struct Lists(Cell<usize>, usize);
    impl Disk for Lists {
        fn list(&self, folder: &Path) -> std::io::Result<Vec<String>> {
            self.0.set(self.0.get() + 1);
            if self.0.get() == self.1 {
                return Err(std::io::Error::other("no list"));
            }
            super::RealDisk.list(folder)
        }
    }
    for (failing, gone) in [(1, false), (2, true)] {
        let home = Scratch::new();
        let dir = home.0.as_path();
        let case = cases().remove(0);
        set_up(&case, dir);
        let (hub, _) = intake(dir, Mood::Fair, &[]);
        let mut said = Said::default();
        let deletion = Deletion::read(&hub, dir, case.request.unwrap());
        assert_eq!(deletion.act(&Lists(Cell::new(0), failing), &mut said), 1);
        let text = said.lines.join("\n");
        assert!(text.contains("cannot be listed (no list)"), "{text}");
        assert_eq!(!dir.join(SPOOL_FILE).exists(), gone, "{text}");
        assert!(dir.join("salt").exists() && dir.join(REFS_FILE).exists());
        assert!(matches!(read_record(dir), RecordSlot::Is(r) if r.cleanup_due()));
    }
}

// T6: a process that died inside a write of the record left its copy; the cleanup takes it.
#[test]
fn a_copy_of_the_record_goes_with_the_cleanup() {
    let home = Scratch::new();
    let dir = home.0.as_path();
    let case = cases().remove(0);
    set_up(&case, dir);
    let copies = [FORGET_PENDING, "last-flush.json"].map(|f| dir.join(format!(".{f}.0123.tmp")));
    for copy in &copies {
        fs::write(copy, "{\"instance_id\":").unwrap();
    }
    let (hub, _) = intake(dir, case.mood, case.held);
    assert_eq!(run(&case, dir, &hub, None).0, Some(0));
    assert!(!copies.iter().any(|c| c.exists()));
}

// Section 4: whatever of the view is another under the locks, nothing is asked, written or removed.
#[test]
fn a_view_that_changed_refuses_every_plan() {
    type Edit = fn(&Path);
    let edits: [(&str, Edit); 4] = [
        (FORGET_PENDING, |d| {
            fs::write(d.join(FORGET_PENDING), "no record").unwrap()
        }),
        ("the salt", |d| {
            fs::write(d.join("salt"), "another").unwrap()
        }),
        ("the salt", |d| fs::remove_file(d.join("salt")).unwrap()),
        ("the last reference", |d| {
            fs::write(d.join(REFS_FILE), "{\"public_ref\":\"T-C\"}\n").unwrap()
        }),
    ];
    for case in cases().into_iter().filter(|c| c.request.is_some()) {
        for (what, edit) in edits {
            let home = Scratch::new();
            let dir = home.0.as_path();
            set_up(&case, dir);
            let (hub, intake) = intake(dir, Mood::Fair, &["T-A"]);
            let deletion = Deletion::read(&hub, dir, case.request.clone().unwrap());
            edit(dir);
            let now = bytes(dir);
            let mut said = Said::default();
            let exit = deletion.act(&super::RealDisk, &mut said);
            let text = said.lines.join("\n");
            assert_eq!(exit, 1, "{}: {text}", case.name);
            assert!(
                text.contains(what) && text.contains("under the locks"),
                "{text}"
            );
            assert_eq!(bytes(dir), now, "{}: {text}", case.name);
            assert!(intake.lock().unwrap().asked.is_empty(), "{text}");
        }
    }
}

// A refused address: a remote plan alone is refused by it.
#[test]
fn a_refused_address_refuses_a_remote_plan_alone() {
    let home = Scratch::new();
    let dir = home.0.as_path();
    let hub = Hub {
        base: "http://unused.invalid/T".into(),
        source: "test".into(),
        error: "that address is refused".into(),
    };
    super::instance_id_in(dir);
    fs::write(dir.join(REFS_FILE), "{\"public_ref\":\"T-A\"}\n").unwrap();
    let before = bytes(dir);
    let mut said = Said::default();
    let remote = Deletion::read(&hub, dir, ask(Command::ForgetMe, None, true).unwrap());
    assert_eq!(remote.act(&super::RealDisk, &mut said), 1);
    assert!(
        said.lines[0].contains("that address is refused"),
        "{said:?}"
    );
    assert_eq!(bytes(dir), before);
    let local = Deletion::read(&hub, dir, ask(Command::Forget, None, true).unwrap());
    assert_eq!(local.act(&super::RealDisk, &mut said), 0, "{said:?}");
    assert!(matches!(read_view(dir).salt, Salt::Absent));
}
