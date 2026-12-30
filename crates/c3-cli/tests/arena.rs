//! The arena, stage 1, end to end through the real `c3` binary: a hand-made task folder (two
//! structured replies on one brief and tree, findings created by a consultation that writes
//! `by_model`) and an older one (findings created before), the judge records severities with
//! `c3 findings --severity`, then `c3 arena`, `c3 arena --cases` and `c3 arena --json`. Nothing
//! reaches a provider; it runs on every platform.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{json, Value};

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!("c3-arena-{tag}-{}-{nanos}", std::process::id()));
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

fn reply(n: i64, provider: &str, model: &str, verdict: &str, ids: &[&str]) -> Value {
    json!({
        "n": n,
        "purpose": "acceptance",
        "reviewer": { "provider": provider, "model": model, "engine": "codex" },
        "lineage": format!("{provider} :: {model}"),
        "coordinator": {
            "provider": "anthropic", "model": "claude-fable-5-2", "engine": "claude",
            "host": "claude-code", "source": "explicit", "in_roster": null, "unresolved": null
        },
        "brief_sha256": "b1",
        "brief_changed_during_review": false,
        "tree_sha256": "t1",
        "tree_changed_during_review": false,
        "base_commit": "c1",
        "structured": true,
        "verdict": verdict,
        "finding_ids": ids,
        "bridge_outcome": "usable reply"
    })
}

/// A finding as a consultation creates it: one creation event, with `by_model` when the
/// consultation already writes it (`None`: created before).
fn finding(id: &str, n: i64, severity: &str, by_model: Option<&str>) -> Value {
    let mut created = json!({
        "when": "2026-12-16T10:00:00+01:00", "status": "proposed", "by": "codex-consult",
        "note": "", "evidence": "", "base_commit": "c1", "tree_sha256": "t1"
    });
    if let Some(m) = by_model {
        created["by_model"] = json!(m);
    }
    json!({
        "id": id, "status": "proposed", "severity": severity, "locations": [],
        "claim": format!("claim {id}"), "trigger": "", "evidence": [], "verification": "",
        "remedy": "", "supersedes": [], "superseded_by": [],
        "source": { "consult": n, "reply": "", "thread": "", "base_commit": "c1", "tree_sha256": "t1" },
        "history": [created], "reviewer_checks": []
    })
}

/// Write one task folder: its ledger and its findings.
fn write_task(repo: &Path, name: &str, consults: Vec<Value>, findings: Vec<Value>) {
    let task = repo.join(".collab").join(name);
    std::fs::create_dir_all(&task).unwrap();
    let sessions = json!({
        "task_id": name, "cwd": "",
        "codex": { "tool": "codex-consult", "consults": consults }
    });
    let findings = json!({ "task_id": name, "findings": findings });
    std::fs::write(
        task.join("sessions.json"),
        serde_json::to_string_pretty(&sessions).unwrap(),
    )
    .unwrap();
    std::fs::write(
        task.join("findings.json"),
        serde_json::to_string_pretty(&findings).unwrap(),
    )
    .unwrap();
}

struct Env {
    work: PathBuf,
    repo: PathBuf,
}

impl Env {
    fn new(tag: &str) -> Env {
        let work = scratch(tag);
        let repo = work.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["config", "user.email", "t@e.com"]);
        git(&repo, &["config", "user.name", "T"]);
        std::fs::write(repo.join("app.txt"), "one\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "init"]);
        std::fs::create_dir_all(work.join("home")).unwrap();
        // Neon accepts with two notes, Astra holds with one blocker and two majors
        let m = Some("claude-fable-5-2");
        write_task(
            &repo,
            "t",
            vec![
                reply(
                    1,
                    "gemini",
                    "gemini-4-neon-high",
                    "ACCEPT",
                    &["F02-1", "F02-2"],
                ),
                reply(
                    2,
                    "openai",
                    "gpt-6.3-astra",
                    "HOLD",
                    &["F03-1", "F03-2", "F03-3"],
                ),
            ],
            vec![
                finding("F02-1", 1, "note", m),
                finding("F02-2", 1, "note", m),
                finding("F03-1", 2, "blocker", m),
                finding("F03-2", 2, "major", m),
                finding("F03-3", 2, "major", m),
            ],
        );
        // an older case: its findings were created before C3 wrote by_model
        write_task(
            &repo,
            "old",
            vec![
                reply(1, "grok", "grok-4.7", "HOLD", &["F02-1"]),
                reply(2, "gemini", "gemini-4-neon-high", "ACCEPT", &["F03-1"]),
            ],
            vec![
                finding("F02-1", 1, "blocker", None),
                finding("F03-1", 2, "note", None),
            ],
        );
        Env { work, repo }
    }

    /// `c3 <args>` in the repo with only this test's switches: no inherited bridge or host
    /// variable, telemetry off, the coordinator named.
    fn c3(&self, args: &[&str]) -> Output {
        self.command(args).output().expect("run c3")
    }

    fn command(&self, args: &[&str]) -> Command {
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
        let home = self.work.join("home");
        cmd.current_dir(&self.repo)
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("CODEX_HOME", &home)
            .env("CODEX_CONSULT_ROSTER", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_HOST_MODEL", "off")
            .env("C3_PRIORS", "off")
            .env("CODEX_CONSULT_COORDINATOR", "anthropic :: claude-fable-5-2")
            .args(args);
        cmd
    }

    fn findings(&self) -> Value {
        self.findings_of("t")
    }

    fn findings_of(&self, task: &str) -> Value {
        let p = self.repo.join(".collab").join(task).join("findings.json");
        serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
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

fn finding_of<'a>(store: &'a Value, id: &str) -> &'a Value {
    store["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == id)
        .unwrap()
}

#[test]
fn a_judged_severity_is_recorded_and_the_arena_rates_it() {
    let e = Env::new("judged");

    // before any judgment: nothing counts, the claimed blocker and majors wait for the judge;
    // the older case is no case: its blocker does not wait, one line counts it
    let older = "older cases left out: 1 (recorded before C3 wrote by_model; they never count)";
    let o = e.c3(&["arena"]);
    let out = text(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(out.contains("no model has a counted case yet"), "{out}");
    assert!(
        out.contains("cases counted: 0; cases that say nothing: 1; findings that wait for the judge: 3 (F03-1, F03-2, F03-3); judge one: c3 findings --task t "),
        "{out}"
    );
    assert!(out.contains(older), "{out}");

    // a judgment in the older case is recorded, but makes no case and asks for nothing
    let o = e.c3(&[
        "findings",
        "--task",
        "old",
        "--id",
        "F02-1",
        "--status",
        "verified",
        "--evidence",
        "ran it",
    ]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(!text(&o).contains("arena:"), "{}", text(&o));
    let o = e.c3(&[
        "findings",
        "--task",
        "old",
        "--id",
        "F02-1",
        "--severity",
        "blocker",
        "--evidence",
        "ran it",
    ]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert_eq!(
        finding_of(&e.findings_of("old"), "F02-1")["judged"]["severity"],
        "blocker"
    );

    // verified without a judged severity: one hint line with the command
    let o = e.c3(&[
        "findings",
        "--task",
        "t",
        "--id",
        "F03-1",
        "--status",
        "verified",
        "--evidence",
        "ran the repro",
    ]);
    let out = text(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(
        out.contains("arena: F03-1 has no judged severity yet; record it: c3 findings --task t --id F03-1 --severity blocker|major|minor|note --evidence \"<what was run>\""),
        "{out}"
    );

    // the judge records the severities: alone, and together with a status
    let o = e.c3(&[
        "findings",
        "--task",
        "t",
        "--id",
        "F03-1",
        "--severity",
        "blocker",
        "--evidence",
        "ran the repro: it crashes",
    ]);
    let out = text(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(out.contains("F03-1 severity judged: blocker."), "{out}");
    assert!(out.contains("[judged=blocker]"), "{out}");
    let o = e.c3(&[
        "findings",
        "--task",
        "t",
        "--id",
        "F03-2",
        "--status",
        "verified",
        "--severity",
        "major",
        "--evidence",
        "ran the test",
    ]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(!text(&o).contains("arena:"), "{}", text(&o));
    let o = e.c3(&[
        "findings",
        "--task",
        "t",
        "--id",
        "F03-3",
        "--severity",
        "major",
        "--evidence",
        "read and ran",
    ]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));

    // a duplicate is judged at its canonical finding: refused, nothing written
    let before = e.findings();
    let o = e.c3(&[
        "findings",
        "--task",
        "t",
        "--id",
        "F02-2",
        "--same-as",
        "F03-1",
        "--severity",
        "major",
        "--evidence",
        "x",
    ]);
    let out = text(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(
        out.contains("F02-2 is the same problem as F03-1: judge the severity there"),
        "{out}"
    );
    assert_eq!(e.findings(), before);

    // the record: `judged` with the coordinator's model, one history event per change, each
    // carrying by_model; an unjudged finding has no `judged` member
    let store = e.findings();
    let f1 = finding_of(&store, "F03-1");
    assert_eq!(f1["status"], "verified");
    assert_eq!(f1["judged"]["severity"], "blocker");
    assert_eq!(f1["judged"]["evidence"], "ran the repro: it crashes");
    assert_eq!(f1["judged"]["by_model"], "claude-fable-5-2");
    let h = f1["history"].as_array().unwrap();
    assert_eq!(h.len(), 3);
    assert_eq!(h[1]["status"], "verified");
    assert_eq!(h[2]["status"], "verified");
    assert_eq!(h[2]["note"], "severity judged: blocker");
    assert_eq!(h[2]["severity"], "blocker");
    assert!(h[1].get("severity").is_none());
    assert!(
        h.iter().all(|e| e["by_model"] == "claude-fable-5-2"),
        "{h:?}"
    );
    assert!(finding_of(&store, "F02-1").get("judged").is_none());

    // the table
    let o = e.c3(&["arena"]);
    let out = text(&o);
    assert_eq!(o.status.code(), Some(0), "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines[0].starts_with("MODEL"), "{out}");
    assert!(lines[1].starts_with("gpt-6.3-astra"), "{out}");
    assert!(lines[1].ends_with("provisional"), "{out}");
    assert!(lines[2].starts_with("gemini-4-neon"), "{out}");
    assert!(
        out.contains(
            "cases counted: 1; cases that say nothing: 0; findings that wait for the judge: 0"
        ),
        "{out}"
    );
    assert!(out.contains(older), "{out}");
    // one task without older cases: no such line
    let out = text(&e.c3(&["arena", "--task", "t"]));
    assert!(!out.contains("older cases"), "{out}");

    // one line per case
    let o = e.c3(&["arena", "--task", "t", "--cases"]);
    let out = text(&o);
    assert!(
        out.contains("case t acceptance #1,#2: gemini-4-neon (#1); gpt-6.3-astra (#2) proven F03-1 F03-2 F03-3; duels: gemini-4-neon 0:100 gpt-6.3-astra"),
        "{out}"
    );

    // the same in JSON, twice the same
    let o = e.c3(&["arena", "--json"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    let models = v["models"].as_array().unwrap();
    assert_eq!(models.len(), 2);
    assert_eq!(models[0]["model"], "gpt-6.3-astra");
    assert_eq!(models[0]["found_alone"], 3);
    assert_eq!(models[0]["cases"], 1);
    assert_eq!(models[0]["provisional"], true);
    assert!(models[0]["rating"].as_i64().unwrap() > 1500);
    assert_eq!(models[1]["model"], "gemini-4-neon");
    assert_eq!(models[1]["missed"], 3);
    assert!(models[1]["rating"].as_i64().unwrap() < 1500);
    assert_eq!(v["cases_counted"], 1);
    assert_eq!(v["cases_silent"], 0);
    assert_eq!(v["cases_older"], 1);
    assert_eq!(v["cases"].as_array().unwrap().len(), 1);
    let one: Value =
        serde_json::from_slice(&e.c3(&["arena", "--task", "t", "--json"]).stdout).unwrap();
    assert!(one.get("cases_older").is_none(), "{one}");
    assert_eq!(v["cases"][0]["duels"][0]["a"], "gemini-4-neon");
    assert_eq!(v["cases"][0]["duels"][0]["score_a"], 0.0);
    assert_eq!(v["cases"][0]["duels"][0]["weight"], 1.0);
    let again: Value = serde_json::from_slice(&e.c3(&["arena", "--json"]).stdout).unwrap();
    assert_eq!(v, again);

    // the judgment taken back: no `judged` member any more
    let o = e.c3(&[
        "findings",
        "--task",
        "t",
        "--id",
        "F03-1",
        "--severity",
        "none",
        "--note",
        "misread the log",
    ]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(finding_of(&e.findings(), "F03-1").get("judged").is_none());

    let _ = std::fs::remove_dir_all(&e.work);
}

/// `c3 work --record | head`: the reader of the output has gone before the first line. A command that only
/// reads ends quietly, without a panic message and with the code of a closed pipe, not with 0. `c3 arena`
/// goes on (its votes' stage follows the output) and ends with 0.
#[test]
fn a_reader_that_has_gone_is_no_error() {
    let e = Env::new("pipe");
    for (args, code) in [
        (&["arena"][..], 0),
        (&["work", "--record"][..], 141),
        (&["doctor"][..], 141),
    ] {
        // the reading end is closed before the start, so the first line already finds nobody
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let o = e.command(args).stdout(writer).output().expect("run c3");
        let err = String::from_utf8_lossy(&o.stderr);
        assert_eq!(o.status.code(), Some(code), "{args:?}: {err}");
        assert!(err.is_empty(), "{args:?}: {err}");
    }
}
