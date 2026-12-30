//! The arena votes end to end through the real `c3` binary, against a loopback hub in this process
//! that runs the accepted crate's `check_request` and `hub_step`: a mark in the ledger, a decision
//! queues the snapshot, the next command's sender delivers it, `c3 arena --sent` and `--forget`,
//! `c3 forget-me`, the two GitHub commands, and what must change nothing. Every run has a scratch home
//! and a loopback intake;
//! nothing reaches a provider. The steps and their failures one by one are in
//! `crates/c3/src/telemetry/votes/tests.rs`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use c3_votes::{Account, CaseMessage, Code, Limits, Payload, RequestKind, Voter};
use c3_votes_client::cases::{read_task, snapshot, Snapshot};
use c3_votes_client::rows::encode_key_file;
use c3_votes_client::{Key, RULES};
use serde_json::{json, Value};

#[path = "../../c3/src/telemetry/votes/test_hub.rs"]
mod test_hub;
use test_hub::{asked, MemHub};

/// The seed of the key the seeded homes have.
const SEED: [u8; 32] = [0xa7; 32];

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!(
        "c3-arena-votes-{tag}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn git(repo: &Path, args: &[&str]) {
    let st = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .status()
        .expect("git on PATH");
    assert!(st.success(), "git {args:?}");
}

/// The hub: its state, and the method and path of every request, the arena's and the others'.
#[derive(Clone)]
struct Hub {
    url: String,
    mem: Arc<Mutex<MemHub>>,
    log: Arc<Mutex<Vec<String>>>,
    /// Its arena answers are followed by more than a client reads: a whole answer, blanks, an `x`.
    runs_on: Arc<Mutex<bool>>,
    /// Its arena answers come in a chunk that is one byte short when the connection ends.
    cut: Arc<Mutex<bool>>,
}

impl Hub {
    fn start() -> Hub {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let hub = Hub {
            url: format!("http://{}/T", listener.local_addr().unwrap()),
            mem: Arc::default(),
            log: Arc::default(),
            runs_on: Arc::default(),
            cut: Arc::default(),
        };
        let h = hub.clone();
        thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                let mut length = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0u8; length];
                let _ = reader.read_exact(&mut body);
                let what: Vec<&str> = first.split_whitespace().take(2).collect();
                h.log.lock().unwrap().push(what.join(" "));
                let arena = what.get(1) == Some(&"/T/v2/arena");
                let (status, body, after) = if arena {
                    let mut a = h.mem.lock().unwrap().answer(&body);
                    if *h.runs_on.lock().unwrap() {
                        a.body.resize(a.body.len() + (1 << 16), b' ');
                        a.body.push(b'x');
                    }
                    (a.status, a.body, a.retry_after)
                } else {
                    (200, br#"{"ok":true,"deleted":3}"#.to_vec(), None)
                };
                let after = after.map_or(String::new(), |s| format!("retry-after: {s}\r\n"));
                let frame = if arena && *h.cut.lock().unwrap() {
                    format!("transfer-encoding: chunked\r\n\r\n{:x}\r\n", body.len() + 1)
                } else {
                    format!("content-length: {}\r\n\r\n", body.len())
                };
                let head = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\n{after}connection: close\r\n{frame}"
                );
                let _ = stream.write_all(&[head.as_bytes(), &body[..]].concat());
            }
        });
        hub
    }

    /// How many requests of the arena it got.
    fn asked(&self) -> usize {
        self.mem.lock().unwrap().bodies.len()
    }

    /// Every body is one of the forms a run without a GitHub command sends, signed, and holds no seed
    /// (K14, K21, K24).
    fn bodies_are_votes(&self, seed: &[u8; 32]) {
        for kind in self.kinds(seed) {
            let votes = matches!(kind, RequestKind::Case | RequestKind::Forget);
            assert!(votes, "{kind:?}");
        }
    }

    /// The kind of every body: each is one of the six forms, signed, and holds no seed.
    fn kinds(&self, seed: &[u8; 32]) -> Vec<RequestKind> {
        let mem = self.mem.lock().unwrap();
        let kind = |b: &Vec<u8>| {
            no_seed(b, seed, "a body");
            asked(b).expect("a body the hub's checks take").1.kind()
        };
        mem.bodies.iter().map(kind).collect()
    }
}

/// The seed's hex, in either case, is not in `bytes` (K21).
fn no_seed(bytes: &[u8], seed: &[u8; 32], what: &str) {
    let hex = c3_votes::hex::encode(seed);
    let text = String::from_utf8_lossy(bytes).to_ascii_lowercase();
    assert!(!text.contains(&hex), "the seed is in {what}");
}

/// A ledger entry with the mark of the seeded key.
fn reply(n: i64, engine: &str, model: &str, verdict: &str, ids: &[&str]) -> Value {
    let consult = format!("c-{n}");
    json!({
        "n": n,
        "consult_id": consult,
        "arena": Key::from_seed(SEED).mark(&consult),
        "purpose": "acceptance",
        "reviewer": { "provider": engine, "model": model, "engine": engine },
        "coordinator": {
            "provider": "anthropic", "model": "claude-fable-5-2", "engine": "claude",
            "host": "claude-code", "source": "explicit", "in_roster": null, "unresolved": null
        },
        "brief_sha256": "b1",
        "tree_sha256": "t1",
        "base_commit": "c1",
        "structured": true,
        "verdict": verdict,
        "finding_ids": ids,
        "bridge_outcome": "usable reply"
    })
}

fn finding(id: &str, n: i64, severity: &str) -> Value {
    json!({
        "id": id, "status": "proposed", "severity": severity, "locations": [],
        "claim": format!("claim {id}"), "trigger": "", "evidence": [], "verification": "",
        "remedy": "", "supersedes": [], "superseded_by": [],
        "source": { "consult": n, "reply": "", "thread": "", "base_commit": "c1", "tree_sha256": "t1" },
        "history": [{
            "when": "2026-12-16T10:00:00+01:00", "status": "proposed", "by": "codex-consult",
            "note": "", "evidence": "", "base_commit": "c1", "tree_sha256": "t1",
            "by_model": "claude-fable-5-2"
        }],
        "reviewer_checks": []
    })
}

struct Env {
    work: PathBuf,
    repo: PathBuf,
    home: PathBuf,
    hub: String,
    /// Everything the runs printed, for the search for the seed.
    said: Mutex<Vec<u8>>,
}

impl Env {
    /// A repository without records and a home whose notice named the votes; no key.
    fn bare(tag: &str, hub: &str) -> Env {
        let work = scratch(tag);
        let repo = work.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["config", "user.email", "t@e.com"]);
        git(&repo, &["config", "user.name", "T"]);
        std::fs::write(repo.join("app.txt"), "one\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "init"]);
        let home = work.join("home");
        let e = Env {
            work,
            repo,
            home,
            hub: hub.to_string(),
            said: Mutex::default(),
        };
        std::fs::create_dir_all(e.tel()).unwrap();
        std::fs::write(e.tel().join("notice-shown"), "2").unwrap();
        e
    }

    /// [`Env::bare`] with the key of [`SEED`] and a task both of whose replies it marked: Grok holds
    /// with a blocker, MiniMax accepts with a note; nothing is decided yet.
    fn seeded(tag: &str, hub: &str) -> Env {
        let e = Env::bare(tag, hub);
        std::fs::create_dir_all(e.task()).unwrap();
        let sessions = json!({
            "task_id": "t", "cwd": "",
            "codex": { "tool": "codex-consult", "consults": [
                reply(1, "grok", "grok-4.7", "HOLD", &["F02-1"]),
                reply(2, "mcode", "MiniMax-M4", "ACCEPT", &["F03-1"]),
            ]}
        });
        let findings = json!({
            "task_id": "t",
            "findings": [finding("F02-1", 1, "blocker"), finding("F03-1", 2, "note")]
        });
        std::fs::write(e.task().join("sessions.json"), sessions.to_string()).unwrap();
        std::fs::write(e.task().join("findings.json"), findings.to_string()).unwrap();
        std::fs::write(
            e.tel().join("arena.key"),
            encode_key_file(&SEED, hub).unwrap(),
        )
        .unwrap();
        e
    }

    fn task(&self) -> PathBuf {
        self.repo.join(".collab").join("t")
    }

    fn tel(&self) -> PathBuf {
        self.home.join(".codex").join("c3").join("telemetry")
    }

    fn c3(&self, telemetry: &str, args: &[&str]) -> Output {
        self.c3_with(telemetry, args, &[])
    }

    /// [`Env::c3`] with more variables set.
    fn c3_with(&self, telemetry: &str, args: &[&str], more: &[(&str, &str)]) -> Output {
        let o = self
            .command(telemetry, args, more)
            .output()
            .expect("run c3");
        self.keep(o)
    }

    /// [`Env::c3`] with `input` on stdin (an answer to a question).
    fn c3_answering(&self, telemetry: &str, args: &[&str], input: &str) -> Output {
        let mut child = self
            .command(telemetry, args, &[])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run c3");
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        self.keep(child.wait_with_output().expect("run c3"))
    }

    fn keep(&self, o: Output) -> Output {
        let mut said = self.said.lock().unwrap();
        said.extend_from_slice(&o.stdout);
        said.extend_from_slice(&o.stderr);
        o
    }

    fn command(&self, telemetry: &str, args: &[&str], more: &[(&str, &str)]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_c3"));
        for (k, _) in std::env::vars() {
            if k.starts_with("CODEX_CONSULT_")
                || k.starts_with("C3_")
                || k.starts_with("CLAUDE")
                || k.starts_with("FAKE_")
                || c3_core::host::is_host_marker(&k)
            {
                cmd.env_remove(&k);
            }
        }
        cmd.current_dir(&self.repo)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("CODEX_HOME", self.home.join(".codex"))
            .env("CODEX_CONSULT_TEST_MODE", "1")
            .env("CODEX_CONSULT_ROSTER", "none")
            .env("CODEX_CONSULT_TELEMETRY", telemetry)
            .env("C3_TELEMETRY_HUB", &self.hub)
            .env("C3_HOST_MODEL", "off")
            .env("C3_PRIORS", "off")
            .env("CODEX_CONSULT_COORDINATOR", "anthropic :: claude-fable-5-2")
            .args(args);
        for (k, v) in more {
            cmd.env(k, v);
        }
        cmd
    }

    /// The judge's decision on a finding: a blocker, proved.
    fn decide(&self, telemetry: &str, id: &str) -> Output {
        let args = [
            "findings",
            "--task",
            "t",
            "--id",
            id,
            "--severity",
            "blocker",
            "--evidence",
            "ran the repro",
        ];
        self.c3(telemetry, &args)
    }

    /// Every message file: its path below `arena-msg/`, its bytes.
    fn messages(&self) -> BTreeMap<String, Vec<u8>> {
        files(&self.tel())
            .into_iter()
            .filter_map(|(p, b)| Some((p.strip_prefix("arena-msg/")?.to_string(), b)))
            .collect()
    }

    /// The files of the votes in the telemetry home.
    fn votes_files(&self) -> BTreeMap<String, Vec<u8>> {
        files(&self.tel())
            .into_iter()
            .filter(|(p, _)| p.contains("arena"))
            .collect()
    }

    /// Every queued message due now.
    fn make_due(&self) {
        for (p, bytes) in self.messages() {
            let at = bytes.iter().position(|b| *b == b'\n').unwrap();
            let due = [b"0", &bytes[at..]].concat();
            std::fs::write(self.tel().join("arena-msg").join(p), due).unwrap();
        }
    }

    /// The pure crate's snapshots of the task's two files as they are, under `key`.
    fn snapshots(&self, key: &Key) -> Vec<CaseMessage> {
        let read = |name: &str| -> Value {
            serde_json::from_slice(&std::fs::read(self.task().join(name)).unwrap()).unwrap()
        };
        read_task(
            "t",
            &read("sessions.json"),
            &read("findings.json"),
            key,
            RULES,
            &c3::telemetry::votes::tables(),
            &c3::arena::LocalIdentity,
        )
        .unwrap()
        .iter()
        .filter_map(|c| match snapshot(c) {
            Snapshot::Message(m) => Some(m),
            _ => None,
        })
        .collect()
    }

    /// The hub stores exactly these snapshots for `key`, each as the first message of its case.
    fn hub_has(&self, hub: &Hub, key: &Key, snapshots: &[CaseMessage]) {
        let mem = hub.mem.lock().unwrap();
        let voter = key.voter();
        let stored: Vec<_> = mem.cases_of(&voter).map(|c| c.state.clone()).collect();
        let want: Vec<_> = snapshots
            .iter()
            .map(|m| c3_votes::merge_message(None, m, &Limits::V2))
            .collect();
        assert_eq!(stored, want);
    }

    /// The seed is in nothing the runs printed and in no file but the key files (K21).
    fn seed_is_nowhere(&self, seed: &[u8; 32]) {
        no_seed(&self.said.lock().unwrap(), seed, "an output");
        for root in [&self.home, &self.repo] {
            for (p, bytes) in files(root) {
                if !p.ends_with("/arena.key") && !p.ends_with("/arena.key.retiring") {
                    no_seed(&bytes, seed, &p);
                }
            }
        }
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.work);
    }
}

/// Every file below `root` with its bytes, by its path with `/`.
fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, d: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = p.strip_prefix(root).unwrap().to_string_lossy();
                let bytes = std::fs::read(&p).unwrap_or_default();
                out.insert(rel.replace('\\', "/"), bytes);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
    .replace("\r\n", "\n")
}

/// What a run that ended zero said.
fn ok(o: &Output) -> String {
    assert_eq!(o.status.code(), Some(0), "{}", text(o));
    text(o)
}

const BACKUPS: &str = "hint: the nightly backups there keep what was deleted for up to 14 days";
/// What a confirmed deletion of the votes says.
const DELETED: &str = "; this run removed the key and its messages here";

// `c3 arena | head`: the reader of the table has gone before the first line. The votes' stage behind the
// output still runs - what is due goes out - and the command ends with 0.
#[test]
fn a_reader_that_has_gone_does_not_stop_the_votes() {
    let hub = Hub::start();
    let e = Env::seeded("gone", &hub.url);
    ok(&e.c3("on", &["arena"]));
    ok(&e.decide("on", "F02-1"));
    e.make_due();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let o = e
        .command("on", &["arena"], &[])
        .stdout(writer)
        .output()
        .expect("run c3");
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(0), "{err}");
    assert!(err.is_empty(), "{err}");
    assert!(e.messages().keys().all(|k| k.ends_with(".ok")));
    assert_eq!(hub.asked(), 1);
}

// K1, K9, K10, K12, K14, K15, K16, K20, K21, K22: a decision queues the snapshot and sends nothing yet;
// neither the flush, the status nor `--sent` sends; the next `c3 arena` sends it once, the file becomes
// `.ok` and the hub holds the pure crate's snapshot of the two files; `--forget` deletes it there.
#[test]
fn a_decision_is_queued_sent_shown_and_deleted() {
    let hub = Hub::start();
    let e = Env::seeded("life", &hub.url);
    let key = Key::from_seed(SEED);
    let voter = key.voter().to_hex();

    ok(&e.c3("on", &["arena"]));
    assert!(e.messages().is_empty(), "nothing is decided yet");
    ok(&e.decide("on", "F02-1"));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let queued = e.messages();
    let snapshots = e.snapshots(&key);
    assert_eq!((queued.len(), snapshots.len()), (1, 1));
    let (path, bytes) = queued.first_key_value().unwrap();
    let signed = key.sign(&Payload::Case(snapshots[0].clone()));
    assert_eq!(path, &format!("{voter}/{}", signed.name.to_hex()));
    let mut lines = bytes.splitn(2, |b| *b == b'\n');
    let due: u64 = std::str::from_utf8(lines.next().unwrap())
        .unwrap()
        .parse()
        .unwrap();
    assert!((now - 120..=now + 86_400).contains(&due), "{due} at {now}");
    assert_eq!(lines.next().unwrap(), [&signed.body[..], b"\n"].concat());
    assert_eq!(hub.asked(), 0, "it is not due yet");

    e.make_due();
    ok(&e.c3("on", &["telemetry", "--flush"]));
    let status = ok(&e.c3("on", &["telemetry", "--status"]));
    let line = format!(
        "arena votes: 1 queued, 0 acknowledged by the hub (voter {voter} at {})",
        hub.url
    );
    assert!(status.contains(&line), "{status}");
    let body = String::from_utf8(signed.body.clone()).unwrap();
    let shown = ok(&e.c3("on", &["arena", "--sent"]));
    assert!(shown.contains(&body), "word for word: {shown}");
    assert!(shown.contains(" - queued, due "), "{shown}");
    assert_eq!(hub.asked(), 0, "the flush, the status and --sent send none");

    // once; with --json the line stays off the standard output
    let o = e.c3("on", &["arena", "--json"]);
    ok(&o);
    let _: Value = serde_json::from_slice(&o.stdout).expect("JSON alone on the standard output");
    let said = String::from_utf8_lossy(&o.stderr).to_string();
    // R45: one clause per answer, named
    assert!(
        said.contains(&format!(
            "arena votes: {} at {}: HTTP 200, confirmed; renamed to .ok",
            signed.name.to_hex(),
            hub.url
        )),
        "{said}"
    );
    assert_eq!(hub.asked(), 1);
    assert_eq!(hub.mem.lock().unwrap().bodies[0], signed.body);
    e.hub_has(&hub, &key, &snapshots);
    let names: Vec<String> = e.messages().into_keys().collect();
    assert_eq!(names, [format!("{path}.ok")]);
    ok(&e.c3("on", &["arena"]));
    assert_eq!(hub.asked(), 1, "a message is sent once");
    let shown = ok(&e.c3("off", &["arena", "--sent"]));
    assert!(shown.contains(&body), "{shown}");
    assert!(shown.contains(" - acknowledged by the hub"), "{shown}");

    // K1: the votes' files are these and no others
    let mine: Vec<String> = e.votes_files().into_keys().collect();
    assert_eq!(
        mine,
        [
            format!("arena-msg/{path}.ok"),
            "arena-send.lock".into(),
            "arena.key".into(),
            "arena.key.lock".into(),
        ]
    );

    let out = ok(&e.c3("on", &["arena", "--forget"]));
    let deleted = format!(
        "arena votes: forget {} at {}: HTTP 200, confirmed, 1 case(s) deleted{DELETED}",
        key.sign(&Payload::Forget).name.to_hex(),
        hub.url
    );
    assert!(out.contains(&deleted), "{out}");
    assert!(out.contains(BACKUPS), "{out}");
    assert_eq!(hub.asked(), 2);
    {
        let mem = hub.mem.lock().unwrap();
        assert!(mem.cases.is_empty());
        assert_eq!(mem.voters.get(&key.voter()), Some(&Voter::Retired));
    }
    assert!(!e.tel().join("arena.key").exists());
    assert!(!e.tel().join("arena.key.retiring").exists());
    assert!(e.messages().is_empty());
    let out = ok(&e.c3("on", &["arena", "--forget"]));
    assert!(out.contains("there is no key here"), "{out}");
    assert!(!out.contains(BACKUPS), "nothing was deleted: {out}");
    assert_eq!(hub.asked(), 2);
    hub.bodies_are_votes(&SEED);
    e.seed_is_nowhere(&SEED);
}

// K19: the key was deleted at the hub before (a home put back from a backup): its `410` retires it,
// and the run's exit code stays.
#[test]
fn a_410_from_the_hub_retires_the_key() {
    let hub = Hub::start();
    let e = Env::seeded("gone", &hub.url);
    let voter = Key::from_seed(SEED).voter();
    hub.mem.lock().unwrap().voters.insert(voter, Voter::Retired);
    ok(&e.decide("on", "F02-1"));
    e.make_due();
    let out = ok(&e.c3("on", &["arena"]));
    let retired = "; the key that signed it was retired here; forget ";
    assert!(out.contains(retired), "{out}");
    assert_eq!(hub.asked(), 2, "the case message, then the forget");
    assert!(!e.tel().join("arena.key").exists());
    assert!(!e.tel().join("arena.key.retiring").exists());
    assert!(e.messages().is_empty());
    hub.bodies_are_votes(&SEED);
    e.seed_is_nowhere(&SEED);
}

// K16, R40: an answer that begins like a confirmation and runs on past what is read, or ends before it is
// whole, confirms nothing: no deletion is reported, the retiring key stays, a message stays queued; a whole
// answer finishes both.
#[test]
fn an_answer_that_is_not_whole_confirms_nothing() {
    for tag in ["runs-on", "cut"] {
        an_answer_spoiled_by(tag);
    }
}

fn an_answer_spoiled_by(tag: &str) {
    let hub = Hub::start();
    let spoiled = if tag == "cut" { &hub.cut } else { &hub.runs_on };
    let e = Env::seeded(tag, &hub.url);
    ok(&e.decide("on", "F02-1"));
    let queued = e.messages();
    assert!(!queued.is_empty());
    e.make_due();
    *spoiled.lock().unwrap() = true;
    ok(&e.c3("on", &["arena"]));
    assert!(hub.asked() > 0, "it was sent");
    assert!(
        e.messages().keys().all(|f| !f.ends_with(".ok")),
        "{:?}",
        e.messages().keys()
    );
    let o = e.c3("on", &["arena", "--forget"]);
    let out = text(&o);
    assert_ne!(o.status.code(), Some(0), "{out}");
    assert!(out.contains(", not confirmed"), "{out}");
    assert!(!out.contains(DELETED) && !out.contains(BACKUPS), "{out}");
    assert!(e.tel().join("arena.key.retiring").exists(), "{out}");
    *spoiled.lock().unwrap() = false;
    let out = ok(&e.c3("on", &["arena", "--forget"]));
    assert!(out.contains(DELETED), "{out}");
    assert!(!e.tel().join("arena.key.retiring").exists(), "{out}");
}

// K7, K23: what is not an allowed run changes nothing of the votes and sends nothing: telemetry off, a
// child of C3, the plugin's spelling, a home whose notice did not name them. Only the deletion runs
// whatever the switch says.
#[test]
fn a_run_that_is_not_allowed_makes_and_sends_nothing() {
    let hub = Hub::start();
    let e = Env::seeded("off", &hub.url);
    ok(&e.decide("on", "F02-1"));
    e.make_due();
    let before = files(&e.tel());
    ok(&e.decide("off", "F03-1"));
    ok(&e.c3("off", &["arena"]));
    ok(&e.c3("off", &["arena", "--sent"]));
    ok(&e.c3("off", &["telemetry", "--status"]));
    assert_eq!(files(&e.tel()), before, "telemetry off: the home stays");

    let before = e.votes_files();
    for child in [("C3_CHILD", "1"), ("C3_PLUGIN_COMPAT", "1")] {
        ok(&e.c3_with("on", &["arena"], &[child]));
        assert_eq!(e.votes_files(), before, "{child:?}");
    }
    for args in [&["arena", "--forget"][..], &["forget-me", "--yes"]] {
        let o = e.c3_with("on", args, &[("C3_CHILD", "1")]);
        assert_eq!(o.status.code(), Some(1), "{}", text(&o));
        assert_eq!(e.votes_files(), before, "{args:?}");
    }
    for level in [Some("1"), None] {
        let marker = e.tel().join("notice-shown");
        match level {
            Some(l) => std::fs::write(&marker, l).unwrap(),
            None => std::fs::remove_file(&marker).unwrap(),
        }
        ok(&e.c3("on", &["arena"]));
        assert_eq!(e.votes_files(), before, "notice level {level:?}");
    }
    assert_eq!(hub.asked(), 0);

    // `c3 arena --forget` needs no switch and no notice
    let out = ok(&e.c3("off", &["arena", "--forget"]));
    assert!(out.contains(", confirmed, 0 case(s) deleted; "), "{out}");
    assert_eq!(hub.asked(), 1);
    assert!(!e.tel().join("arena.key").exists());
}

// K24-K27: `--confirm-github` makes the key of a new home, prints the code and the hub's page, asks every
// five seconds, and ends zero once the code was typed there between two questions; `--forget-github`
// removes the link and leaves the key. A run that is not allowed sends neither.
#[test]
fn a_github_link_is_confirmed_and_forgotten() {
    let hub = Hub::start();
    let page = hub.url.replace("/T", "/F/arena");
    hub.mem.lock().unwrap().page = Some(page.clone());
    let e = Env::bare("github", &hub.url);
    for args in [["arena", "--confirm-github"], ["arena", "--forget-github"]] {
        let o = e.c3("off", &args);
        assert_eq!(o.status.code(), Some(1), "{}", text(&o));
        let why = "arena votes: refused: telemetry is off; no GitHub request was sent.";
        assert!(text(&o).contains(why), "{}", text(&o));
        let o = e.c3_with("on", &args, &[("C3_CHILD", "1")]);
        assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    }
    assert_eq!(hub.asked(), 0);
    assert!(!e.tel().join("arena.key").exists());

    let child = e
        .command("on", &["arena", "--confirm-github"], &[])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run c3");
    let end = Instant::now() + Duration::from_secs(60);
    while hub.asked() < 2 && Instant::now() < end {
        thread::sleep(Duration::from_millis(50));
    }
    let code = Code::from_bits(0).written();
    let typed = hub.mem.lock().unwrap().typed(&code, [9; 32]);
    let out = ok(&e.keep(child.wait_with_output().expect("run c3")));
    assert!(typed, "{out}");
    let file = std::fs::read(e.tel().join("arena.key")).unwrap();
    let file = c3_votes_client::rows::decode_key_file(&file).unwrap();
    let voter = file.key().voter();
    for line in [
        format!(" at {}: HTTP 200, confirmed.\narena votes:   code: {code}   (good for 600 s)\narena votes:   page: {page}\narena votes:   open the page, sign in there with the GitHub account these votes shall count for, and type the code.\nhint: ", hub.url),
        format!("arena votes: link_status at {}: HTTP 200: confirmed - the votes of this key now count for that GitHub account.\n", hub.url),
        "hint: whoever types the code while it is good links their own GitHub account: give it to nobody\n".into(),
    ] {
        assert!(out.contains(&line), "{line}\n{out}");
    }
    let account = || hub.mem.lock().unwrap().account(&voter).cloned();
    assert!(matches!(account(), Some(Account::Confirmed { .. })));

    let out = ok(&e.c3("on", &["arena", "--forget-github"]));
    let removed = ": HTTP 200, confirmed: the hub holds no GitHub link of this key.\n";
    assert!(out.contains(removed), "{out}");
    assert_eq!(account(), Some(Account::None));
    let asks = RequestKind::LinkStatus;
    assert_eq!(
        hub.kinds(&file.seed),
        [RequestKind::Link, asks, asks, RequestKind::Unlink]
    );
    // K25: the key and its lock, and nothing of the attempt
    let mine: Vec<String> = e.votes_files().into_keys().collect();
    assert_eq!(mine, ["arena.key", "arena.key.lock"]);
    let mem = hub.mem.lock().unwrap();
    let nonce = match asked(&mem.bodies[0]) {
        Some((_, Payload::Link(nonce))) => nonce.to_hex(),
        other => panic!("{other:?}"),
    };
    let said = String::from_utf8_lossy(&e.said.lock().unwrap()).to_lowercase();
    assert!(!said.contains(&nonce), "{said}");
    e.seed_is_nowhere(&file.seed);
}

// K13, K15, R13: a hub that takes the connection and never answers: one request, then the sender
// stops; the run costs at most the bound and its exit code stays; `--forget` ends nonzero and keeps the
// key for the next try.
#[test]
fn a_hub_that_does_not_answer_costs_at_most_the_bound() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/T", listener.local_addr().unwrap());
    let open = Arc::new(Mutex::new(Vec::new()));
    let held = open.clone();
    thread::spawn(move || {
        for s in listener.incoming().flatten() {
            held.lock().unwrap().push(s);
        }
    });
    let e = Env::seeded("silent", &url);
    ok(&e.decide("on", "F02-1"));
    // two more messages of the same key
    let key = Key::from_seed(SEED);
    for i in 1..=2 {
        let m = CaseMessage::over(key.case_id(&format!("{i:064}")), RULES).unwrap();
        let signed = key.sign(&Payload::Case(m));
        let folder = e.tel().join("arena-msg").join(key.voter().to_hex());
        std::fs::write(
            folder.join(signed.name.to_hex()),
            [b"0\n", &signed.body[..], b"\n"].concat(),
        )
        .unwrap();
    }
    e.make_due();
    let before = e.messages();
    assert_eq!(before.len(), 3);
    let t0 = Instant::now();
    ok(&e.c3("off", &["arena"]));
    let without = t0.elapsed();
    let t0 = Instant::now();
    let out = ok(&e.c3("on", &["arena"]));
    let cost = t0.elapsed().saturating_sub(without);
    assert!(
        out.contains(
            ", not confirmed; left: a message, .ok absent; 2 due message(s) not sent (no answer ("
        ),
        "{out}"
    );
    assert!(cost < Duration::from_secs(12), "{cost:?}");
    assert_eq!(open.lock().unwrap().len(), 1, "it stops at the first");
    assert_eq!(e.messages(), before);

    let o = e.c3("on", &["arena", "--forget"]);
    let out = text(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    let said = format!(" at {url}: no answer (");
    assert!(out.contains(&said), "{out}");
    assert!(out.contains("hint: c3 arena --forget asks again"), "{out}");
    assert!(!out.contains(BACKUPS), "{out}");
    assert!(e.tel().join("arena.key.retiring").exists());
    assert_eq!(e.messages(), before, "nothing goes before it is confirmed");
}

// K16: `c3 forget-me` deletes the votes first, after the yes, with and without `--local`; the rest goes
// on whatever that ended with and touches none of the votes' files; nonzero when it did not finish.
#[test]
fn forget_me_deletes_the_votes_first() {
    let hub = Hub::start();
    let salt = |e: &Env| {
        c3::telemetry::instance_id_in(&e.tel());
        e.tel().join("salt")
    };

    // answered no: nothing changes; then yes, with a stored reference: the votes, then the intake
    let e = Env::seeded("me", &hub.url);
    ok(&e.decide("on", "F02-1"));
    let salt_file = salt(&e);
    std::fs::write(
        e.tel().join("refs.ndjson"),
        "{\"public_ref\":\"CC-7Q\",\"when\":\"2026-12-18T10:00:00Z\"}\n",
    )
    .unwrap();
    let before = files(&e.tel());
    let out = ok(&e.c3_answering("on", &["forget-me"], "n\n"));
    assert!(
        out.contains("This asks the hub that the arena key here names, if there is a key by then"),
        "{out}"
    );
    assert!(
        out.contains("codex-telemetry: nothing was asked and nothing removed."),
        "{out}"
    );
    assert_eq!(files(&e.tel()), before);
    assert!(hub.log.lock().unwrap().is_empty());
    let out = ok(&e.c3_answering("on", &["forget-me"], "y\n"));
    let log = hub.log.lock().unwrap().clone();
    assert_eq!(log.len(), 2, "{log:?}");
    assert_eq!(log[0], "POST /T/v2/arena");
    assert!(log[1].starts_with("DELETE /T/v2/instances/"), "{log:?}");
    assert_eq!(out.matches(BACKUPS).count(), 1, "{out}");
    assert!(!e.tel().join("arena.key").exists() && !salt_file.exists());

    // --local deletes them at the hub as well
    let e = Env::seeded("me-local", &hub.url);
    let salt_file = salt(&e);
    let out = ok(&e.c3("on", &["forget-me", "--local", "--yes"]));
    assert!(out.contains(DELETED), "{out}");
    assert!(out.contains(BACKUPS), "{out}");
    assert!(!e.tel().join("arena.key").exists() && !salt_file.exists());

    // (F39-2) a stored reference that is none stops nothing
    let e = Env::seeded("me-bad-ref", &hub.url);
    let salt_file = salt(&e);
    std::fs::write(
        e.tel().join("refs.ndjson"),
        "{\"public_ref\":\"no/ref\",\"when\":\"2026-12-18T10:00:00Z\"}\n",
    )
    .unwrap();
    let out = ok(&e.c3("on", &["forget-me", "--local", "--yes"]));
    assert!(out.contains(DELETED), "{out}");
    assert!(!e.tel().join("arena.key").exists() && !salt_file.exists());

    // (R41) a typed one that is none is a usage error, also while an earlier cleanup is due
    let e = Env::seeded("me-typed", &hub.url);
    salt(&e);
    std::fs::write(
        e.tel().join("forget-pending.json"),
        json!({"instance_id": "x", "public_ref": "CC-7Q", "since": "2026-12-20T10:00:00Z",
               "attempts": 1, "last_error": "", "phase": "cleaning"})
        .to_string(),
    )
    .unwrap();
    let (before, asked) = (files(&e.tel()), hub.log.lock().unwrap().len());
    for typed in ["no/ref", "   ", ""] {
        for command in [&["forget-me"][..], &["telemetry", "--forget"]] {
            let o = e.c3("on", &[command, &["--public-ref", typed, "--yes"]].concat());
            assert_eq!(o.status.code(), Some(1), "{}", text(&o));
            assert!(text(&o).contains("is not a public_ref"), "{}", text(&o));
            assert_eq!(files(&e.tel()), before);
            assert_eq!(hub.log.lock().unwrap().len(), asked);
        }
    }

    // the stored references cannot be read (a folder of that name): the votes go, the rest is untouched and
    // the exit says so; without a key nothing is
    for args in [
        &["forget-me", "--yes"][..],
        &["forget-me", "--local", "--yes"],
    ] {
        let e = Env::seeded("me-unread", &hub.url);
        let salt_file = salt(&e);
        std::fs::create_dir(e.tel().join("refs.ndjson")).unwrap();
        for deleted in [true, false] {
            let o = e.c3("on", args);
            let out = text(&o);
            assert_eq!(o.status.code(), Some(1), "{args:?} {out}");
            let refs = e.tel().join("refs.ndjson");
            let why = format!(
                "refused: the references {} cannot be read (",
                refs.display()
            );
            assert_eq!(out.matches(&why).count(), 1, "{out}");
            let hint = "hint: --public-ref <ref> names a reference";
            assert_eq!(out.matches(hint).count(), 1, "{out}");
            assert_eq!(out.contains(DELETED), deleted, "{out}");
            assert_eq!(out.contains("there is no key here"), !deleted, "{out}");
            assert!(salt_file.exists() && !e.tel().join("arena.key").exists());
        }
    }

    // no reference: the votes alone; without a key, a refusal
    let e = Env::seeded("me-votes", &hub.url);
    let salt_file = salt(&e);
    let out = ok(&e.c3("on", &["forget-me", "--yes"]));
    assert!(out.contains(DELETED), "{out}");
    let none =
        "codex-telemetry: this run found no instance with a reference of a delivered complaint";
    assert!(out.contains(none), "{out}");
    assert!(!e.tel().join("arena.key").exists() && salt_file.exists());
    let o = e.c3("on", &["forget-me", "--yes"]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("there is no key here"), "{}", text(&o));

    // the votes cannot be deleted - no hub, or a file that holds no key: the rest goes on, the votes'
    // files stay, the exit is not zero
    for bad_file in [false, true] {
        let e = Env::seeded("me-bad", "http://127.0.0.1:9/T");
        let salt_file = salt(&e);
        let mut kept = "arena.key.retiring";
        if bad_file {
            std::fs::write(e.tel().join("arena.key"), "no key").unwrap();
            kept = "arena.key";
        }
        let o = e.c3("on", &["forget-me", "--local", "--yes"]);
        let out = text(&o);
        assert_eq!(o.status.code(), Some(1), "{out}");
        let why = if bad_file {
            "arena votes: this step asked no forget: the key could not be read ("
        } else {
            " at http://127.0.0.1:9/T: no answer ("
        };
        assert!(out.contains(why), "{out}");
        assert!(out.contains("hint: c3 arena --forget asks again"), "{out}");
        assert!(!out.contains(BACKUPS), "{out}");
        assert!(e.tel().join(kept).exists(), "{out}");
        assert!(!salt_file.exists(), "the rest went on: {out}");
    }
}

// K20: a key file that holds no key: `c3 arena` and `--sent` say it and name the file, also with
// telemetry off; nothing is sent.
#[test]
fn a_key_file_that_holds_no_key_is_said() {
    let hub = Hub::start();
    let e = Env::seeded("nokey", &hub.url);
    ok(&e.decide("on", "F02-1"));
    e.make_due();
    let file = e.tel().join("arena.key");
    std::fs::write(&file, "garbage").unwrap();
    let before = e.messages();
    let said = format!("{} holds no key", file.display());
    // an allowed run says it of its snapshot and of its sender; a display, that it read without a lock
    for (telemetry, args, times) in [
        ("on", &["arena"][..], 2),
        ("off", &["arena"], 1),
        ("on", &["arena", "--sent"], 1),
        ("on", &["telemetry", "--status"], 1),
    ] {
        let out = ok(&e.c3(telemetry, args));
        assert_eq!(
            out.matches(&said).count(),
            times,
            "{telemetry} {args:?}: {out}"
        );
        let read = out.matches("as read just now, without the lock").count();
        assert_eq!(read, times % 2, "{telemetry} {args:?}: {out}");
    }
    let o = e.c3("on", &["arena", "--forget"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).contains(&said), "{}", text(&o));
    assert_eq!(std::fs::read(&file).unwrap(), b"garbage");
    // the key gone, its messages left: said as well, and the next allowed run removes them
    std::fs::remove_file(&file).unwrap();
    let out = ok(&e.c3("off", &["arena"]));
    assert!(
        out.contains("no key here, and a run that finds none sends none of them"),
        "{out}"
    );
    assert_eq!(e.messages(), before);
    let out = ok(&e.c3("on", &["arena"]));
    assert!(
        out.contains("the messages of a lost key were removed"),
        "{out}"
    );
    assert!(!out.contains("stays at the hub"), "{out}");
    assert!(e.messages().is_empty());
    assert_eq!(hub.asked(), 0);
}

/// The variables of a consultation that asks no vendor and starts nothing beside itself.
const QUIET: [(&str, &str); 5] = [
    ("C3_CONFIG", "none"),
    ("C3_CI_CHECK", "off"),
    ("C3_BRANCH_CHECK", "off"),
    ("C3_UPDATE_CHECK", "off"),
    ("C3_MAINTAIN", "off"),
];

// K7, R18, R32: the notice names the votes to a home that has the older marker, once; the run that shows
// it makes nothing. A marker that cannot be looked up is not there, so the whole notice is shown - on
// every consultation, since no marker can be written either - and no vote is ever made.
#[test]
fn the_notice_comes_before_the_first_vote() {
    let hub = Hub::start();
    let e = Env::bare("notice", &hub.url);
    std::fs::write(e.tel().join("notice-shown"), "1").unwrap();
    let no_engine = e.work.join("no-such-codex.exe");
    let no_engine = no_engine.to_string_lossy().to_string();
    let mut quiet = QUIET.to_vec();
    quiet.push(("CODEX_CONSULT_EXE", &no_engine));
    let probe = ["consult", "--task", "probe", "--prompt", "x"];
    let out = text(&e.c3_with("on", &probe, &quiet));
    assert!(out.contains("C3 telemetry also sends arena votes"), "{out}");
    assert!(!out.contains("C3 telemetry is on."), "{out}");
    assert_eq!(
        std::fs::read_to_string(e.tel().join("notice-shown")).unwrap(),
        "2"
    );
    assert!(!e.tel().join("arena.key").exists(), "{out}");
    let out = text(&e.c3_with("on", &probe, &quiet));
    assert!(!out.contains("arena votes"), "once: {out}");

    // the real home's .codex is a regular file (Linux: NotADirectory below it)
    let file_home = e.work.join("filehome");
    std::fs::create_dir_all(&file_home).unwrap();
    std::fs::write(file_home.join(".codex"), "not a folder").unwrap();
    let mut homes = vec![file_home.to_string_lossy().to_string()];
    // Windows answers NotFound below a file; a name it refuses fails the lookup there
    if cfg!(windows) {
        homes.push(e.work.join("no|home").to_string_lossy().to_string());
    }
    let codex_home = e.home.join(".codex").to_string_lossy().to_string();
    for home in &homes {
        for round in 1..=2 {
            let mut vars = quiet.clone();
            vars.extend([
                ("HOME", home.as_str()),
                ("USERPROFILE", home.as_str()),
                ("CODEX_HOME", codex_home.as_str()),
            ]);
            let o = e.c3_with("on", &probe, &vars);
            let out = String::from_utf8_lossy(&o.stdout);
            for part in [
                "C3 telemetry is on.",
                "C3 telemetry also sends arena votes",
                "`c3 forget-me` asks the hub to delete",
            ] {
                assert!(
                    out.contains(part),
                    "home {home}, consultation {round}:\n{}",
                    text(&o)
                );
            }
        }
    }
    assert!(!e.tel().join("arena.key").exists());
    assert!(file_home.join(".codex").is_file());
    assert_eq!(hub.asked(), 0);
}

/// Real consultations with a fake codex (`docs/port/fake-clis.md`): Windows only, as it is a `.cmd`.
#[cfg(windows)]
mod consultations {
    use super::*;
    use c3_votes_client::rows::decode_key_file;

    const FAKE_CMD: &str = "@echo off\r\nset \"FAKE_CODEX_ARGS=%*\"\r\npowershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0fake-codex.ps1\"\r\nexit /b %ERRORLEVEL%\r\n";
    const FAKE_PS1: &str = r#"$ErrorActionPreference = 'Stop'
$raw = [string]$env:FAKE_CODEX_ARGS
if ($raw -match '--version') { Write-Output 'codex-cli 0.155.1-fake'; exit 0 }
if ($raw -match '^\s*login\s+status(\s|$)') { [Console]::Error.WriteLine('Logged in using ChatGPT'); exit 0 }
$o = $null
if ($raw -match '(?:^| )-o (?:"([^"]+)"|(\S+))') { $o = $(if ($Matches[1]) { $Matches[1] } else { $Matches[2] }) }
$null = [Console]::In.ReadToEnd()
$tid = [guid]::NewGuid().ToString()
[Console]::Out.Write("{""type"":""thread.started"",""thread_id"":""$tid""}`n")
[Console]::Out.Write("{""type"":""turn.started""}`n")
[Console]::Out.Flush()
if ($o -and $env:FAKE_CODEX_REPLY) { [IO.File]::Copy($env:FAKE_CODEX_REPLY, $o, $true) }
[Console]::Out.Write("{""type"":""turn.completed"",""usage"":{""input_tokens"":1000,""cached_input_tokens"":200,""cache_write_input_tokens"":0,""output_tokens"":300,""reasoning_output_tokens"":40}}`n")
exit 0
"#;
    const HOLD: &str = r#"{"schema_version":"1","verdict":"HOLD","verdict_reason":"r","reply_markdown":"m","findings":[{"severity":"blocker","locations":[{"path":"app.txt","line":1}],"claim":"app.txt is wrong","trigger":"t","evidence":[{"kind":"read-code","reference":"app.txt:1","observation":"o"}],"verification":"v","remedy":"r","supersedes":[]}],"prior_findings":[],"unproven":[],"first_run_checklist":[]}"#;
    const ROSTER: &str = r#"{"roster_version":1,"reviewers":[{"provider":"ZAI","model":"glm-5.3"},{"provider":"openai","model":"gpt-5.1"}]}"#;
    const CODEX_TOML: &str = "model = \"gpt-5.1\"\n\n[model_providers.ZAI]\nbase_url = \"https://api.z.ai/api/v1\"\nenv_key = \"RT_ZAI_KEY\"\nwire_api = \"responses\"\n";

    /// A consultation with the fake codex; no vendor key of this machine reaches it.
    fn consult(e: &Env, args: &[&str]) -> Output {
        let w = |name: &str, text: &str| {
            let p = e.work.join(name);
            std::fs::write(&p, text).unwrap();
            p
        };
        std::fs::write(e.home.join(".codex").join("config.toml"), CODEX_TOML).unwrap();
        w("fake-codex.ps1", FAKE_PS1);
        let fake = w("fake-codex.cmd", FAKE_CMD);
        // a case is the replies to one brief: a run with `--prompt` alone makes none
        std::fs::write(e.task().join("b.md"), "Is app.txt right?\n").unwrap();
        let mut all = vec!["consult", "--task", "t", "--brief", ".collab/t/b.md"];
        all.extend(args);
        let mut cmd = e.command("on", &all, &QUIET);
        for (k, _) in std::env::vars_os() {
            let Some(name) = k.to_str() else { continue };
            let upper = name.to_ascii_uppercase();
            if c3::maintain::env::is_secret_env(name)
                || upper == "GROK_HOME"
                || upper == "AGY_ACCOUNT"
            {
                cmd.env_remove(&k);
            }
        }
        cmd.env("RT_ZAI_KEY", "zai-test-key")
            .env("CODEX_CONSULT_EXE", &fake)
            .env("CODEX_CONSULT_ROSTER", w("roster.json", ROSTER))
            .env("CODEX_CONSULT_HEALTH", "none")
            .env("FAKE_CODEX_REPLY", w("reply.json", HOLD))
            .arg("--codex-exe")
            .arg(&fake);
        e.keep(cmd.output().expect("run c3"))
    }

    fn entries(e: &Env) -> Vec<Value> {
        let v: Value =
            serde_json::from_slice(&std::fs::read(e.task().join("sessions.json")).unwrap())
                .unwrap();
        v["codex"]["consults"].as_array().unwrap().clone()
    }

    // K8, K12, R17: a panel makes one key; every member's entry carries that key's mark of its own
    // consultation; a decision makes the snapshot; the next panel sends it once, after all its members.
    #[test]
    fn a_panel_marks_each_member_and_sends_once() {
        let hub = Hub::start();
        let e = Env::bare("panel", &hub.url);
        std::fs::create_dir_all(e.task().join("handoffs")).unwrap();
        let panel = ["--panel", "--purpose", "acceptance"];
        ok(&consult(&e, &panel));
        let file = decode_key_file(&std::fs::read(e.tel().join("arena.key")).unwrap()).unwrap();
        assert_eq!(file.intake, hub.url);
        let key = file.key();
        let marks_are_right = |entries: &[Value]| {
            for c in entries {
                let id = c["consult_id"].as_str().unwrap();
                assert_eq!(c["arena"], key.mark(id), "{id}");
                assert!(c.get("telemetry").is_none());
            }
        };
        let first = entries(&e);
        assert_eq!(first.len(), 2, "{first:#?}");
        marks_are_right(&first);
        assert_eq!(hub.asked(), 0);

        let id = first[0]["finding_ids"][0].as_str().unwrap().to_string();
        ok(&e.decide("on", &id));
        assert_eq!(e.messages().len(), 1);
        let snapshots = e.snapshots(&key);
        e.make_due();
        let out = ok(&consult(&e, &panel));
        assert_eq!(hub.asked(), 1, "once per panel: {out}");
        assert_eq!(out.matches("arena votes: ").count(), 1, "{out}");
        let said = ": HTTP 200, confirmed; renamed to .ok";
        assert!(out.contains(said), "{out}");
        e.hub_has(&hub, &key, &snapshots);
        let all = entries(&e);
        assert_eq!(all.len(), 4);
        marks_are_right(&all);
        hub.bodies_are_votes(&file.seed);
        e.seed_is_nowhere(&file.seed);
    }

    // K8, K23: a single consultation has its mark; `--telemetry off` for a run gives it none, makes no
    // key and adds none later.
    #[test]
    fn a_consultation_with_telemetry_off_has_no_mark() {
        let hub = Hub::start();
        let e = Env::bare("single", &hub.url);
        std::fs::create_dir_all(e.task().join("handoffs")).unwrap();
        let one = ["--provider", "openai", "--model", "gpt-5.1"];
        ok(&consult(&e, &[&one[..], &["--telemetry", "off"]].concat()));
        assert!(entries(&e)[0].get("arena").is_none());
        assert!(!e.tel().join("arena.key").exists());
        ok(&consult(&e, &one));
        let file = decode_key_file(&std::fs::read(e.tel().join("arena.key")).unwrap()).unwrap();
        let all = entries(&e);
        let id = all[1]["consult_id"].as_str().unwrap();
        assert_eq!(all[1]["arena"], file.key().mark(id));
        assert!(all[0].get("arena").is_none(), "a mark is never added later");
        assert_eq!(hub.asked(), 0);
        e.seed_is_nowhere(&file.seed);
    }
    /// Wait for the background run that `started` announced: the id is in the line that says how to
    /// come back to it.
    fn wait_for(e: &Env, started: &str) -> String {
        let id = started
            .split("--status --id ")
            .nth(1)
            .and_then(|r| r.split_whitespace().next())
            .unwrap_or_else(|| panic!("no id in {started}"));
        let wait = ["consult", "--task", "t", "--wait", "--id", id];
        ok(&e.c3("on", &[&wait[..], &["--wait-timeout-sec", "90"]].concat()))
    }

    // K7, K8, K12: the background of `--detach` is the run its starter asked for - its entry has the
    // mark, what is due goes out at its end - and one told to run without telemetry stays without.
    #[test]
    fn a_background_run_votes_as_its_starter_would() {
        let hub = Hub::start();
        let e = Env::bare("detach", &hub.url);
        std::fs::create_dir_all(e.task().join("handoffs")).unwrap();
        let one = ["--provider", "openai", "--model", "gpt-5.1", "--detach"];
        wait_for(
            &e,
            &ok(&consult(&e, &[&one[..], &["--telemetry", "off"]].concat())),
        );
        assert!(entries(&e)[0].get("arena").is_none());
        assert!(!e.tel().join("arena.key").exists());
        wait_for(&e, &ok(&consult(&e, &one)));
        let file = decode_key_file(&std::fs::read(e.tel().join("arena.key")).unwrap()).unwrap();
        let all = entries(&e);
        let id = all[1]["consult_id"].as_str().unwrap();
        assert_eq!(all[1]["arena"], file.key().mark(id));
        e.seed_is_nowhere(&file.seed);
    }

    // K7: the starter shows the notice, so its background makes no vote yet; the next run does.
    #[test]
    fn the_background_of_the_run_that_showed_the_notice_makes_no_vote() {
        let hub = Hub::start();
        let e = Env::bare("detach-notice", &hub.url);
        std::fs::create_dir_all(e.task().join("handoffs")).unwrap();
        let notice = e.tel().join("notice-shown");
        std::fs::remove_file(&notice).unwrap();
        let one = ["--provider", "openai", "--model", "gpt-5.1", "--detach"];
        wait_for(&e, &ok(&consult(&e, &one)));
        assert!(notice.exists(), "the starter showed it");
        assert!(entries(&e)[0].get("arena").is_none());
        assert!(!e.tel().join("arena.key").exists());
        wait_for(&e, &ok(&consult(&e, &one)));
        assert!(entries(&e)[1].get("arena").is_some());
    }
}

/// (F20-3, F20-4 of votes-b-delta) A salt that cannot be read may name this installation: no event is made
/// under another name, and `--status` calls no file missing that is there and cannot be read.
#[test]
fn no_event_is_made_beside_a_salt_that_cannot_be_read() {
    let hub = Hub::start();
    let e = Env::seeded("salt-unread", &hub.url);
    for name in ["salt", "last-flush.json"] {
        std::fs::create_dir(e.tel().join(name)).unwrap();
    }
    let sessions = e.task().join("sessions.json");
    let text = std::fs::read_to_string(&sessions).unwrap();
    let id = "0c7a2c1e-5d1b-4f0e-9a51-3f6a1b2c4d5e";
    std::fs::write(&sessions, text.replace("\"c-1\"", &format!("\"{id}\""))).unwrap();
    let rate = ["findings", "--task", "t", "--rate", "1", "--useful", "yes"];
    ok(&e.c3("on", &rate));
    let status = ok(&e.c3("on", &["telemetry", "--status"]));
    assert!(!status.contains("none yet"), "{status}");
    assert!(!status.contains("last flush : never"), "{status}");
    assert!(status.contains("not spooled: 1 event(s)"), "{status}");
    assert!(!e.tel().join("spool.ndjson").exists(), "{status}");
    std::fs::create_dir(e.tel().join("spool.ndjson")).unwrap();
    let status = ok(&e.c3("on", &["telemetry", "--status"]));
    assert!(
        status.contains("how much it holds is not known"),
        "{status}"
    );
    assert!(!status.contains("0 complaint(s)"), "{status}");
}
