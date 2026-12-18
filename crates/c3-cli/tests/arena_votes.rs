//! The arena, stage 2, end to end through the real `c3` binary against a small loopback hub
//! inside the test: a judged decision plans a vote, `c3 arena` says so in one line and - once the
//! vote is due - starts the detached sender, which sends it (one signed request to `/T/v2/arena`),
//! `c3 arena --sent` shows it word for word, and
//! `c3 forget-me` deletes it at the hub (no public reference needed) before the key goes. With
//! telemetry off nothing is recorded. Nothing reaches a provider.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{json, Value};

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

/// Every request the hub got: its path and its body.
type Log = Arc<Mutex<Vec<(String, Value)>>>;

/// The loopback hub: every request's path and body is kept; a case is stored, a forget deletes.
fn spawn_hub() -> (String, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let log = Arc::new(Mutex::new(Vec::new()));
    let log2 = log.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            let path = first.split_whitespace().nth(1).unwrap_or("").to_string();
            let mut content_length = 0usize;
            let mut line = String::new();
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    content_length = v.trim().parse().unwrap_or(0);
                }
            }
            let mut buf = vec![0u8; content_length];
            let _ = reader.read_exact(&mut buf);
            let body: Value = serde_json::from_slice(&buf).unwrap_or(Value::Null);
            let payload: Value = body["payload"]
                .as_str()
                .and_then(|p| serde_json::from_str(p).ok())
                .unwrap_or(Value::Null);
            let answer = match payload["kind"].as_str() {
                Some("case") => json!({"ok": true, "state": "stored", "rev": payload["rev"]}),
                Some("forget") => json!({"ok": true, "deleted": {"cases": 1}}),
                _ => json!({"ok": false, "error": "unknown kind"}),
            }
            .to_string();
            log2.lock().unwrap().push((path, body));
            let resp = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
                answer.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
    (format!("http://{addr}/T"), log)
}

fn reply(n: i64, engine: &str, model: &str, verdict: &str, ids: &[&str]) -> Value {
    json!({
        "n": n,
        "purpose": "acceptance",
        "reviewer": { "provider": engine, "model": model, "engine": engine },
        "coordinator": {
            "provider": "anthropic", "model": "claude-fable-5-2", "engine": "claude",
            "host": "claude-code", "source": "explicit", "in_roster": null, "unresolved": null
        },
        "brief_sha256": "b1",
        "tree_sha256": "t1",
        "base_commit": "c1",
        "telemetry": "on",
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
}

impl Env {
    fn new(tag: &str, hub: &str) -> Env {
        let work = scratch(tag);
        let repo = work.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["config", "user.email", "t@e.com"]);
        git(&repo, &["config", "user.name", "T"]);
        std::fs::write(repo.join("app.txt"), "one\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "init"]);
        // Grok holds with a blocker, MiniMax accepts with a note
        let task = repo.join(".collab").join("t");
        std::fs::create_dir_all(&task).unwrap();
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
        std::fs::write(task.join("sessions.json"), sessions.to_string()).unwrap();
        std::fs::write(task.join("findings.json"), findings.to_string()).unwrap();
        let home = work.join("home");
        // the notice that names the votes was shown (the marker lives in the real home)
        let tel = home.join(".codex").join("c3").join("telemetry");
        std::fs::create_dir_all(&tel).unwrap();
        std::fs::write(tel.join("notice-shown"), "2").unwrap();
        Env {
            work,
            repo,
            home,
            hub: hub.to_string(),
        }
    }

    fn tel(&self) -> PathBuf {
        self.home.join(".codex").join("c3").join("telemetry")
    }

    fn c3(&self, telemetry: &str, args: &[&str]) -> Output {
        self.c3_with(telemetry, args, &[])
    }

    /// [`Env::c3`] with more variables set.
    fn c3_with(&self, telemetry: &str, args: &[&str], more: &[(&str, &str)]) -> Output {
        self.command(telemetry, args, more)
            .output()
            .expect("run c3")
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
        child.wait_with_output().expect("run c3")
    }

    fn command(&self, telemetry: &str, args: &[&str], more: &[(&str, &str)]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_c3"));
        for (k, _) in std::env::vars() {
            if k.starts_with("CODEX_CONSULT_")
                || k.starts_with("C3_")
                || k.starts_with("CLAUDE")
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

    fn state(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.tel().join("arena-votes.json")).unwrap())
            .unwrap()
    }

    /// Every vote due now. Saved through the records' own save: they read only with their sum.
    fn make_due(&self) {
        use c3::telemetry::votes::state;
        let mut s = self.state();
        for c in s["cases"].as_object_mut().unwrap().values_mut() {
            for v in c["votes"].as_array_mut().unwrap() {
                v["due"] = json!("2000-01-01T00:00:00Z");
            }
        }
        let s: state::State = serde_json::from_value(s).unwrap();
        state::save(&self.tel(), &s).unwrap();
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
    .replace("\r\n", "\n")
}

#[test]
#[ignore = "arena votes are not switched on in 0.2.24"]
fn a_decision_becomes_a_signed_vote_and_forget_me_deletes_it() {
    let (hub, log) = spawn_hub();
    let e = Env::new("vote", &hub);

    // telemetry off: the decision is written, nothing of the votes
    let judge = [
        "findings",
        "--task",
        "t",
        "--id",
        "F02-1",
        "--severity",
        "blocker",
        "--evidence",
        "ran the repro",
    ];
    let o = e.c3("off", &judge);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let out = text(&e.c3("off", &["arena"]));
    assert!(
        out.contains("votes: off (CODEX_CONSULT_TELEMETRY) - nothing is recorded or sent"),
        "{out}"
    );
    assert!(!e.tel().join("arena-votes.json").exists());
    assert!(!e.tel().join("arena.key").exists());

    // telemetry on: `c3 arena` plans it (due within a day), no key yet
    let o = e.c3("on", &["arena"]);
    let out = text(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(out.contains("votes: 0 sent, 1 due (from "), "{out}");
    assert!(!e.tel().join("arena.key").exists());
    assert!(log.lock().unwrap().is_empty());

    // due now: `c3 arena` starts the detached sender, which sends it - one signed request
    e.make_due();
    let o = e.c3("on", &["arena"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let t0 = std::time::Instant::now();
    // read loosely: the sender may be replacing the file at that moment
    let sent_yet = || {
        std::fs::read_to_string(e.tel().join("arena-votes.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .is_some_and(|v| v.to_string().contains(r#""state":"sent""#))
    };
    while !sent_yet() {
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(60),
            "the detached sender sent nothing: {}",
            e.state()
        );
        thread::sleep(std::time::Duration::from_millis(200));
    }
    let sent = log.lock().unwrap().clone();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].0, "/T/v2/arena");
    let body = &sent[0].1;
    assert_eq!(body.as_object().unwrap().len(), 3, "{body}");
    assert_eq!(body["key"].as_str().unwrap().len(), 64);
    assert_eq!(body["sig"].as_str().unwrap().len(), 128);
    let payload = body["payload"].as_str().unwrap();
    let p: Value = serde_json::from_str(payload).unwrap();
    assert_eq!(p["kind"], "case");
    assert_eq!(p["rev"], 1);
    assert_eq!(p["units"], 1);
    assert_eq!(
        p["players"],
        json!([
            {"m": "grok-4-7", "proven": [1], "lost": [], "lower": []},
            {"m": "minimax-m4", "proven": [], "lost": [], "lower": []}
        ])
    );
    // the key file never shows in a line
    let seed = std::fs::read_to_string(e.tel().join("arena.key")).unwrap();
    let o = e.c3("on", &["arena", "--sent"]);
    let out = text(&o);
    assert!(out.contains(payload), "{out}");
    assert!(out.contains("rev 1 sent"), "{out}");
    assert!(!out.contains(seed.trim()), "{out}");
    let out = text(&e.c3("on", &["telemetry", "--status"]));
    assert!(out.contains("arena key  : "), "{out}");
    assert!(!out.contains(seed.trim()), "{out}");
    let out = text(&e.c3("on", &["arena"]));
    assert!(out.contains("votes: 1 sent, 0 due, 0 waiting"), "{out}");

    // forget-me without a public reference: the votes alone, then the key
    let o = e.c3("on", &["forget-me", "--yes"]);
    let out = text(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(
        out.contains("the hub deleted this installation's arena votes (1 case(s))"),
        "{out}"
    );
    let sent = log.lock().unwrap().clone();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1].1["payload"], r#"{"v":1,"kind":"forget"}"#);
    assert_eq!(sent[1].1["key"], body["key"]);
    assert!(!e.tel().join("arena.key").exists());
    assert!(e.state()["cases"].as_object().unwrap().is_empty());

    let _ = std::fs::remove_dir_all(&e.work);
}

// (F02-1 of release-0.2.24) An entry of an older C3 does not say whether its run had telemetry on: the
// local arena counts it, no vote names it.
#[test]
#[ignore = "arena votes are not switched on in 0.2.24"]
fn a_reply_of_an_older_c3_is_never_voted() {
    let (hub, log) = spawn_hub();
    let e = Env::new("older", &hub);
    let sessions = e.repo.join(".collab").join("t").join("sessions.json");
    let mut s: Value = serde_json::from_slice(&std::fs::read(&sessions).unwrap()).unwrap();
    let older = s["codex"]["consults"][1].as_object_mut().unwrap();
    assert_eq!(older.remove("telemetry"), Some(json!("on")));
    std::fs::write(&sessions, s.to_string()).unwrap();
    let judge = "findings --task t --id F02-1 --severity blocker --evidence ran";
    let o = e.c3("on", &judge.split(' ').collect::<Vec<_>>());
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let o = e.c3("on", &["arena", "--cases"]);
    let out = text(&o);
    assert!(out.contains("minimax-m4"), "{out}");
    assert!(out.contains("votes: 0 sent, 0 due, 0 waiting"), "{out}");
    assert!(!e.tel().join("arena-votes.json").exists());
    assert!(log.lock().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&e.work);
}

// In test mode votes go only to a loopback hub.
#[test]
#[ignore = "arena votes are not switched on in 0.2.24"]
fn test_mode_sends_votes_only_to_a_loopback_hub() {
    let (hub, log) = spawn_hub();
    let named = hub.replace("127.0.0.1", "localhost");
    let e = Env::new("loopback", &named);
    let o = e.c3(
        "on",
        &[
            "findings",
            "--task",
            "t",
            "--id",
            "F02-1",
            "--severity",
            "blocker",
            "--evidence",
            "ran the repro",
        ],
    );
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(e.tel().join("arena-votes.json").exists());
    e.make_due();
    let o = e.c3("on", &["telemetry", "--flush"]);
    assert!(text(&o).contains("arena votes: skipped - "), "{}", text(&o));
    assert!(log.lock().unwrap().is_empty());
    assert!(!e.tel().join("arena.key").exists());
    let _ = std::fs::remove_dir_all(&e.work);
}

// (0.2.24) The arena votes are not switched on in this release: with telemetry on, a decision, the
// arena, its three vote commands, a flush, the status and a local forget-me make no file of the votes,
// ask nothing of the hub's arena, and say nothing of votes but that they are not switched on; the
// first-run notice is the one without them, and its marker says 1 (so the release that switches the
// votes on shows their paragraph to everyone).
#[test]
fn votes_are_switched_off() {
    let (hub, log) = spawn_hub();
    let e = Env::new("switchedoff", &hub);
    let marker = e.tel().join("notice-shown");
    std::fs::remove_file(&marker).unwrap();
    let mut said = String::new();
    let mut run = |args: &[&str], more: &[(&str, &str)]| {
        let o = e.c3_with("on", args, more);
        let t = text(&o);
        said.push_str(&t);
        (o.status.code(), t)
    };
    // a consultation shows the notice first; its launcher is missing, so it ends there
    let no_engine = e.work.join("no-such-codex.exe");
    let no_engine = no_engine.to_string_lossy().to_string();
    let quiet = [
        ("CODEX_CONSULT_EXE", no_engine.as_str()),
        ("C3_CONFIG", "none"),
        ("C3_CI_CHECK", "off"),
        ("C3_BRANCH_CHECK", "off"),
        ("C3_UPDATE_CHECK", "off"),
        ("C3_MAINTAIN", "off"),
    ];
    let (_, notice) = run(&["consult", "--task", "probe", "--prompt", "x"], &quiet);
    assert!(notice.contains("C3 telemetry is on."), "{notice}");
    assert_eq!(
        std::fs::read_to_string(&marker).ok().as_deref(),
        Some("1"),
        "{notice}"
    );
    let decide = [
        "findings",
        "--task",
        "t",
        "--id",
        "F02-1",
        "--status",
        "verified",
        "--severity",
        "blocker",
        "--evidence",
        "ran the repro",
    ];
    let (code, out) = run(&decide, &[]);
    assert_eq!(code, Some(0), "{out}");
    let (code, out) = run(&["arena"], &[]);
    assert_eq!(code, Some(0), "{out}");
    let off =
        "c3 arena: arena votes are not switched on in this release; nothing is recorded or sent.";
    for (args, exit) in [
        (["arena", "--sent"], 0),
        (["arena", "--confirm-github"], 1),
        (["arena", "--forget-github"], 1),
    ] {
        let (code, out) = run(&args, &[]);
        assert_eq!((code, out.trim()), (Some(exit), off), "{args:?}");
    }
    let (_, out) = run(&["telemetry", "--flush"], &[]);
    assert!(!out.contains("arena"), "{out}");
    let (code, out) = run(&["telemetry", "--status"], &[]);
    assert_eq!(code, Some(0), "{out}");
    assert!(
        out.contains("arena votes: not switched on in this release (nothing is recorded or sent)"),
        "{out}"
    );
    // (F30-2) the words that ship with the votes off, each checked; every miss is listed at once
    let mut wrong: Vec<String> = Vec::new();
    let has_vote = |t: &str| {
        (t.replace("c3-arena-votes-", "c3-scratch-").lines())
            .any(|l| l.to_lowercase().contains("vote"))
    };
    // the help names none of the votes' commands
    for help in ["--help", "-h"] {
        let (_, out) = run(&["arena", help], &[]);
        for word in ["--sent", "--confirm-github", "--forget-github"] {
            if out.contains(word) {
                wrong.push(format!("c3 arena {help} names {word}:\n{out}"));
            }
        }
        if has_vote(&out) {
            wrong.push(format!("c3 arena {help} speaks of votes:\n{out}"));
        }
    }
    // no reference stored and no --local: the refusal of 0.2.23
    let (code, out) = run(&["forget-me"], &[]);
    let refusal = "c3 forget-me: no public reference is stored (a delivered complaint's public_ref proves ownership of this instance), so the intake cannot be asked to delete anything; nothing was sent and nothing removed. --public-ref <ref> names one; --local removes the LOCAL data only (the intake keeps what was sent).";
    if (code, out.trim()) != (Some(1), refusal) {
        wrong.push(format!("forget-me without a reference: {code:?}\n{out}"));
    }
    // a delivered complaint's reference stored, the question answered no: the question of 0.2.23,
    // nothing asked of the intake
    let refs = e.tel().join("refs.ndjson");
    std::fs::write(
        &refs,
        "{\"public_ref\":\"CC-7Q\",\"when\":\"2026-12-18T10:00:00Z\"}\n",
    )
    .unwrap();
    let id = c3::telemetry::instance_id_in(&e.tel());
    let question = format!(
        "This asks {hub} to erase every event and complaint of instance {id}, then - once the intake confirmed it - deletes the local telemetry salt, spool and references under {}.",
        e.tel().display()
    );
    let mut answered_no = |what: &str, args: &[&str]| {
        let o = e.c3_answering("on", args, "n\n");
        let out = text(&o);
        if !out.contains(&question)
            || !out.contains("Cancelled. Nothing was deleted.")
            || o.status.code() != Some(0)
            || has_vote(&out)
        {
            wrong.push(format!(
                "forget-me {what}, answered no: {:?}\n{out}\nexpected: {question}",
                o.status.code()
            ));
        }
    };
    answered_no("with a reference", &["forget-me"]);
    // (F33-3) a reference that is no public_ref is asked about as in 0.2.23 (the forget checks it
    // once the answer is yes), and a stored one with spaces around it is not refused
    answered_no(
        "--public-ref bad/ref",
        &["forget-me", "--public-ref", "bad/ref"],
    );
    std::fs::write(
        &refs,
        "{\"public_ref\":\" CC-7Q \",\"when\":\"2026-12-18T11:00:00Z\"}\n",
    )
    .unwrap();
    answered_no("with the stored reference ' CC-7Q '", &["forget-me"]);
    std::fs::remove_file(&refs).unwrap();
    assert!(wrong.is_empty(), "{}", wrong.join("\n---\n"));
    let (code, out) = run(&["forget-me", "--local", "--yes"], &[]);
    assert_eq!(code, Some(0), "{out}");

    let arena: Vec<String> = std::fs::read_dir(e.tel())
        .unwrap()
        .flatten()
        .map(|f| f.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with("arena"))
        .collect();
    assert!(arena.is_empty(), "{arena:?}");
    let asked: Vec<String> = (log.lock().unwrap().iter())
        .map(|(path, _)| path.clone())
        .filter(|p| p.contains("arena") || p.contains("/v2/instances/"))
        .collect();
    assert!(asked.is_empty(), "{asked:?}");
    // the scratch folder of this test is named after the file: not a word of the output
    let said = said.replace("c3-arena-votes-", "c3-scratch-");
    let votes: Vec<&str> = (said.lines())
        .filter(|l| l.to_lowercase().contains("vote"))
        .filter(|l| !l.contains("not switched on in this release"))
        .collect();
    assert!(votes.is_empty(), "{votes:#?}");
    let _ = std::fs::remove_dir_all(&e.work);
}

// (F33-2) With the votes off the notice is decided as in 0.2.23: a marker that cannot be looked up is
// not there, so the notice is shown - again on the next consultation, since no marker can be written
// either - while telemetry works from a separate writable CODEX_HOME.
#[test]
fn the_notice_shows_when_its_marker_cannot_be_looked_up() {
    let (hub, _log) = spawn_hub();
    let e = Env::new("noticehome", &hub);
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
    let no_engine = e.work.join("no-such-codex.exe");
    let no_engine = no_engine.to_string_lossy().to_string();
    let mut wrong: Vec<String> = Vec::new();
    for home in &homes {
        for round in 1..=2 {
            let o = e.c3_with(
                "on",
                &["consult", "--task", "probe", "--prompt", "x"],
                &[
                    ("HOME", home.as_str()),
                    ("USERPROFILE", home.as_str()),
                    ("CODEX_HOME", codex_home.as_str()),
                    ("CODEX_CONSULT_EXE", no_engine.as_str()),
                    ("C3_CONFIG", "none"),
                    ("C3_CI_CHECK", "off"),
                    ("C3_BRANCH_CHECK", "off"),
                    ("C3_UPDATE_CHECK", "off"),
                    ("C3_MAINTAIN", "off"),
                ],
            );
            let out = String::from_utf8_lossy(&o.stdout);
            if !out.contains("C3 telemetry is on.")
                || !out
                    .contains("Run `c3 forget-me` to erase everything this installation ever sent.")
                || out.contains("arena votes")
            {
                wrong.push(format!("home {home}, consultation {round}:\n{}", text(&o)));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n---\n"));
    assert!(file_home.join(".codex").is_file());
    let _ = std::fs::remove_dir_all(&e.work);
}
