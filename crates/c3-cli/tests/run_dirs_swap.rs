//! (0.3.0) A run's files stay in the directories its start checked (`c3_core::run_fs`), end to end
//! through the real `c3` binary: the task directory, `handoffs/` or `work/` is exchanged for a link
//! to another directory while the run is on its way - right after its start (the race hook), or in
//! the middle of the reviewer's or worker's turn (the fake CLI does it) - for a single
//! consultation, a detached one, a panel and a work run. Each time nothing may appear at the link's
//! target, and the run's records are in the directory that was checked.
//!
//! Unix only: on Windows the held handle refuses the exchange itself. Nothing reaches a real
//! provider or intake.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

/// What both fake CLIs do first: the exchange that the file `swap` beside them names
/// (`<directory>|<link target>`), once. A file, because a worker's environment is cleaned.
const SWAP: &str = r#"
if [ -f "${0%/*}/swap" ]; then
  s="$(cat "${0%/*}/swap")"; d="${s%%|*}"; t="${s#*|}"
  if [ ! -L "$d" ]; then mv "$d" "$d.c3-race-orig" && ln -s "$t" "$d"; fi
fi
"#;

const CODEX: &str = r#"
o=""; p=""
for a in "$@"; do
  [ "$p" = "-o" ] && o="$a"
  p="$a"
done
echo '{"type":"thread.started","thread_id":"0190aaaa-1111-7111-8111-111111111111"}'
echo '{"type":"turn.started"}'
[ -n "$o" ] && cp "$FAKE_REPLY" "$o"
echo '{"type":"turn.completed","usage":{"input_tokens":1000,"cached_input_tokens":200,"cache_write_input_tokens":0,"output_tokens":300,"reasoning_output_tokens":40}}'
exit 0
"#;

const CLAUDE: &str = r#"
echo touched >worker-touched.txt
echo '{"type":"system","subtype":"init","session_id":"11111111-1111-1111-1111-111111111111","model":"glm-5.3"}'
echo '{"type":"result","subtype":"success","is_error":false,"num_turns":3,"result":"Changed one file.","usage":{"input_tokens":10,"output_tokens":5}}'
exit 0
"#;

/// A panel's roster: its only entry is the fake codex.
const PANEL_ROSTER: &str =
    r#"{"roster_version":1,"reviewers":[{"provider":"openai","model":"gpt-5.1"}]}"#;
const ADVISE: &str = r#"{"schema_version":"1","verdict":"ADVISE","verdict_reason":"r","reply_markdown":"m","findings":[],"prior_findings":[],"unproven":[],"first_run_checklist":[]}"#;
const ROSTER: &str = r#"{"roster_version":1,"reviewers":[{"provider":"openai","model":"gpt-5.1"},{"provider":"ZAI-claude","engine":"claude","model":"glm-5.3","auth":"endpoint","endpoint":{"base_url":"https://api.z.ai/api/anthropic","env_key":"WB_FAKE_ZAI_TOKEN"},"plan":"zai","roles":["worker"]}]}"#;

struct Env {
    work: PathBuf,
    repo: PathBuf,
    target: PathBuf,
}

fn script(p: &Path, text: &str) {
    std::fs::write(p, text).unwrap();
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn setup(tag: &str) -> Env {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let work = std::env::temp_dir().join(format!("c3-swap-{tag}-{}-{nanos}", std::process::id()));
    let repo = work.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    for args in [
        &["init", "-q"][..],
        &["config", "user.email", "t@e.com"],
        &["config", "user.name", "T"],
        &["commit", "-q", "--allow-empty", "-m", "init"],
    ] {
        let o = Command::new("git").arg("-C").arg(&repo).args(args).output();
        assert!(o.unwrap().status.success(), "git {args:?}");
    }
    for d in ["home", "userhome", "claude-config", "elsewhere"] {
        std::fs::create_dir_all(work.join(d)).unwrap();
    }
    std::fs::write(work.join("home/config.toml"), "model = \"gpt-5.1\"\n").unwrap();
    std::fs::write(work.join("reply.json"), ADVISE).unwrap();
    std::fs::write(work.join("roster.json"), ROSTER).unwrap();
    std::fs::write(work.join("brief.md"), "Create worker-touched.txt.").unwrap();
    script(
        &work.join("fake-codex.sh"),
        &format!(
            "#!/bin/sh\ncase \"$*\" in\n*--version*) echo 'codex-cli 0.155.1-fake'; exit 0;;\n\"login status\"*) echo 'Logged in using ChatGPT' >&2; exit 0;;\nesac\ncat >/dev/null\n{SWAP}{CODEX}"
        ),
    );
    script(
        &work.join("fake-claude.sh"),
        &format!(
            "#!/bin/sh\ncase \"$*\" in\n*--version*) echo '2.1.300 (Claude Code)'; exit 0;;\nesac\ncat >/dev/null\n{SWAP}{CLAUDE}"
        ),
    );
    let target = work.join("elsewhere");
    Env { work, repo, target }
}

impl Env {
    /// `.collab/t` or a directory in it.
    fn dir(&self, sub: &str) -> PathBuf {
        let t = self.repo.join(".collab").join("t");
        if sub.is_empty() {
            t
        } else {
            t.join(sub)
        }
    }

    /// Where the checked directory [`Env::dir`]`(sub)` lies after `swapped` was exchanged.
    fn checked(&self, swapped: &str, sub: &str) -> PathBuf {
        let aside = |d: PathBuf| {
            let mut n = d.into_os_string();
            n.push(".c3-race-orig");
            PathBuf::from(n)
        };
        match (swapped, sub) {
            ("", "") => aside(self.dir("")),
            ("", s) => aside(self.dir("")).join(s),
            (a, b) if a == b => aside(self.dir(a)),
            (_, b) => self.dir(b),
        }
    }

    /// One `c3` command with `swapped` exchanged for a link to `elsewhere/`: at the race point
    /// `at`, or by the fake CLI (`at` = `turn`). `<point>#away` only renames it, `<point>#swap_dir`
    /// puts the real directory `elsewhere/` in its place.
    fn c3(&self, args: &[&str], swapped: &str, at: &str) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_c3"));
        for (k, _) in std::env::vars() {
            if ["CODEX_CONSULT_", "FAKE_", "C3_", "ANTHROPIC_", "CLAUDE"]
                .iter()
                .any(|p| k.starts_with(p))
                || c3_core::host::is_host_marker(&k)
            {
                cmd.env_remove(&k);
            }
        }
        let spec = format!("{}|{}", self.dir(swapped).display(), self.target.display());
        if at == "turn" {
            std::fs::write(self.work.join("swap"), spec).unwrap();
        } else {
            let (at, how) = match at.split_once('#') {
                Some((at, how)) => (at, format!("{how}:")),
                None => (at, String::new()),
            };
            let line = format!("{at}|{how}{spec}");
            cmd.env("CODEX_CONSULT_TEST_CONTAIN_RACE", line);
        }
        let home = self.work.join("userhome");
        cmd.current_dir(&self.repo)
            .env("CODEX_HOME", self.work.join("home"))
            .env("HOME", &home)
            .env("CLAUDE_CONFIG_DIR", self.work.join("claude-config"))
            .env("CODEX_CONSULT_EXE", self.work.join("fake-codex.sh"))
            .env("CODEX_CONSULT_CLAUDE_EXE", self.work.join("fake-claude.sh"))
            .env("CODEX_CONSULT_ROSTER", self.work.join("roster.json"))
            .env("CODEX_CONSULT_HEALTH", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_TELEMETRY_HUB", "http://127.0.0.1:9/T")
            .env("C3_PRIORS", "off")
            .env("CODEX_CONSULT_TEST_MODE", "1")
            .env("WB_FAKE_ZAI_TOKEN", "wb-fake-token")
            .env("FAKE_REPLY", self.work.join("reply.json"))
            .args(args)
            .stdin(Stdio::null());
        cmd.output().expect("run c3")
    }

    /// The exchange happened, and nothing arrived where the link points.
    fn assert_nothing_elsewhere(&self, swapped: &str, what: &str) {
        let link = std::fs::symlink_metadata(self.dir(swapped)).unwrap();
        assert!(link.file_type().is_symlink(), "{what}: no exchange");
        let got = names(&self.target);
        assert!(got.is_empty(), "{what}: at the link's target: {got:?}");
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.work);
        }
    }
}

fn names(d: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(d)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn text(o: &Output) -> String {
    format!(
        "exit {:?}\n{}{}",
        o.status.code(),
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn json(p: &Path) -> Value {
    std::fs::read(p)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}

/// The consultation's records are whole and in the checked directories: the ledger with its one
/// entry, no recovery record left, the handoff, the raw reply and the events.
fn assert_consult_records(e: &Env, swapped: &str, what: &str) {
    let task = e.checked(swapped, "");
    let ledger = json(&task.join("sessions.json"));
    assert_eq!(
        ledger["codex"]["consults"].as_array().map(Vec::len),
        Some(1),
        "{what}: {ledger:#}"
    );
    assert_eq!(
        ledger["codex"]["consults"][0]["bridge_outcome"], "usable reply",
        "{what}"
    );
    let own = names(&task);
    assert!(
        own.contains(&".consult.lock".to_string()),
        "{what}: {own:?}"
    );
    assert!(
        !own.iter().any(|n| n.starts_with(".consult.pending")),
        "{what}: {own:?}"
    );
    let hand = names(&e.checked(swapped, "handoffs"));
    for ext in [".md", ".reply.json", ".events.jsonl"] {
        assert!(
            hand.iter().any(|n| n.ends_with(ext)),
            "{what}: no {ext}: {hand:?}"
        );
    }
    for d in [task, e.checked(swapped, "handoffs")] {
        assert!(!names(&d).iter().any(|n| n.ends_with(".tmp")), "{what}");
    }
}

const CONSULT: [&str; 7] = [
    "consult",
    "--task",
    "t",
    "--prompt",
    "x",
    "--reply-name",
    "a",
];

#[test]
fn a_single_consultation_keeps_its_records_when_a_directory_is_swapped() {
    for swapped in ["", "handoffs"] {
        for at in ["run-started", "turn"] {
            let e = setup("single");
            let what = format!("single, '{swapped}' at {at}");
            let o = e.c3(
                &[&CONSULT[..], &["--provider", "openai"]].concat(),
                swapped,
                at,
            );
            assert_eq!(o.status.code(), Some(0), "{what}: {}", text(&o));
            e.assert_nothing_elsewhere(swapped, &what);
            assert_consult_records(&e, swapped, &what);
        }
    }
}

#[test]
fn a_detached_consultation_keeps_its_records_when_a_directory_is_swapped() {
    for swapped in ["", "handoffs"] {
        for at in ["background-started", "turn"] {
            let e = setup("detached");
            let what = format!("detached, '{swapped}' at {at}");
            let args = [&CONSULT[..], &["--provider", "openai", "--detach"]].concat();
            let o = e.c3(&args, swapped, at);
            assert_eq!(o.status.code(), Some(0), "{what}: {}", text(&o));
            let status = || {
                [e.checked(swapped, ""), e.dir("")]
                    .iter()
                    .flat_map(|d| {
                        names(d)
                            .into_iter()
                            .filter(|n| n.ends_with(".status.json"))
                            .map(|n| json(&d.join(n)))
                            .collect::<Vec<_>>()
                    })
                    .next()
                    .unwrap_or(Value::Null)
            };
            let end = Instant::now() + Duration::from_secs(90);
            while status()["state"] != "done" && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(100));
            }
            let s = status();
            assert_eq!(s["state"], "done", "{what}: {s:#}");
            e.assert_nothing_elsewhere(swapped, &what);
            if at == "turn" {
                assert_eq!(s["exit"], 0, "{what}: {s:#}");
                assert_consult_records(&e, swapped, &what);
            } else {
                // The run inside the background checks the directories by name once more: it
                // refuses the link, and the status file in the checked directory says so.
                assert_eq!(s["exit"], 1, "{what}: {s:#}");
                let why = s["summary"].as_str().unwrap_or("");
                assert!(why.contains("is a link"), "{what}: {s:#}");
            }
        }
    }
}

const PANEL: [&str; 10] = [
    "consult",
    "--task",
    "t",
    "--panel",
    "--prompt",
    "x",
    "--purpose",
    "checkpoint",
    "--reply-name",
    "a",
];

#[test]
fn a_panel_member_keeps_its_records_when_a_directory_is_swapped() {
    for swapped in ["", "handoffs"] {
        for at in ["member-started", "turn"] {
            let e = setup("panel");
            std::fs::write(e.work.join("roster.json"), PANEL_ROSTER).unwrap();
            let what = format!("panel, '{swapped}' at {at}");
            let o = e.c3(&PANEL, swapped, at);
            assert_eq!(o.status.code(), Some(0), "{what}: {}", text(&o));
            e.assert_nothing_elsewhere(swapped, &what);
            assert_consult_records(&e, swapped, &what);
        }
    }
}

/// A member gets the path, not the panel's handle: the exchange before it starts is a link at ITS
/// start, which refuses it.
#[test]
fn a_panel_swapped_before_its_members_start_refuses_them() {
    for swapped in ["", "handoffs"] {
        let e = setup("panel-early");
        std::fs::write(e.work.join("roster.json"), PANEL_ROSTER).unwrap();
        let o = e.c3(&PANEL, swapped, "run-started");
        let t = text(&o);
        assert_ne!(o.status.code(), Some(0), "{t}");
        e.assert_nothing_elsewhere(swapped, &t);
        assert!(
            json(&e.checked(swapped, "").join("sessions.json")).is_null(),
            "{t}"
        );
    }
}

/// After a second check in the same process: the name `swapped` is still missing, or still the empty
/// replacement, and the checked `handoffs/` got no reply.
fn assert_bound_once(e: &Env, swapped: &str, how: &str, said: &str, what: &str) {
    let now = e.dir(swapped);
    if how == "away" {
        assert!(!now.exists(), "{what}: made again: {:?}", names(&now));
    } else {
        assert!(names(&now).is_empty(), "{what}: {:?}", names(&now));
        let why = "is not the directory this process checked";
        assert!(said.contains(why), "{what}: {said}");
    }
    assert!(e.checked(swapped, "").is_dir(), "{what}");
    let hand = names(&e.checked(swapped, "handoffs"));
    assert!(hand.is_empty(), "{what}: {hand:?}");
}

/// A process checks its directories once: a member after it took over its record, and a detached
/// background after its start, neither make a directory that is gone again nor go on in another one
/// that has its name.
#[test]
fn a_process_never_binds_a_second_directory() {
    for swapped in ["", "handoffs"] {
        for how in ["away", "swap_dir"] {
            let e = setup("member-twice");
            std::fs::write(e.work.join("roster.json"), PANEL_ROSTER).unwrap();
            let what = format!("member, '{swapped}' {how}");
            let o = e.c3(&PANEL, swapped, &format!("member-accepted#{how}"));
            let t = text(&o);
            assert_ne!(o.status.code(), Some(0), "{what}: {t}");
            assert_bound_once(&e, swapped, how, &t, &what);

            let e = setup("detached-twice");
            let what = format!("detached, '{swapped}' {how}");
            let args = [&CONSULT[..], &["--provider", "openai", "--detach"]].concat();
            let o = e.c3(&args, swapped, &format!("background-started#{how}"));
            assert_eq!(o.status.code(), Some(0), "{what}: {}", text(&o));
            let end = Instant::now() + Duration::from_secs(90);
            let status = loop {
                let dir = e.checked(swapped, "");
                let s = names(&dir)
                    .into_iter()
                    .find(|n| n.ends_with(".status.json"))
                    .map(|n| json(&dir.join(n)))
                    .unwrap_or(Value::Null);
                if s["state"] == "done" || Instant::now() > end {
                    break s;
                }
                std::thread::sleep(Duration::from_millis(100));
            };
            assert_eq!(status["exit"], 1, "{what}: {status:#}");
            assert_bound_once(&e, swapped, how, &status.to_string(), &what);
        }
    }
}

/// The member's first write is the rewrite of its reserved recovery record. A record that matches
/// its spec, planted where the task directory's link leads, stays as it is: the directories are
/// checked before the rewrite. (Without the link the same member takes the same record over.)
#[test]
fn a_member_does_not_rewrite_a_record_behind_a_link() {
    for linked in [false, true] {
        let e = setup("member-planted");
        std::fs::write(e.work.join("roster.json"), PANEL_ROSTER).unwrap();
        let parent = std::process::id();
        let id = "11111111-2222-4333-8444-555555555555";
        let spec = serde_json::json!({
            "id": id, "position": 1, "of": 1, "roster_position": 1, "provider": "openai",
            "model": "gpt-5.1", "engine": "codex", "n": 1, "nn": 1, "parent_pid": parent,
            "args": {"collab_dir": ".collab", "mode": "new", "prompt": "x", "reply_name": "a",
                     "purpose": "checkpoint", "telemetry": "off"},
        });
        let spec_file = e.work.join("member.spec");
        let spec: c3::panel::member::MemberSpec = serde_json::from_value(spec).unwrap();
        std::fs::write(&spec_file, spec.to_wire().unwrap()).unwrap();
        let dir = if linked { e.target.clone() } else { e.dir("") };
        std::fs::create_dir_all(dir.join("handoffs")).unwrap();
        if linked {
            std::fs::create_dir_all(e.repo.join(".collab")).unwrap();
            std::os::unix::fs::symlink(&dir, e.dir("")).unwrap();
        }
        let record = dir.join(".consult.pending-01.json");
        let planted = serde_json::json!({
            "state": "reserved", "n": 1, "nn": "01", "pid": parent, "start_time": "",
            "panel": {"id": id, "parent_pid": parent, "parent_start_time": ""},
        })
        .to_string();
        std::fs::write(&record, &planted).unwrap();
        let file = spec_file.to_string_lossy().to_string();
        let o = e.c3(
            &["consult", "--task", "t", "--panel-spec-file", &file],
            "",
            "none",
        );
        let t = text(&o);
        let kept = std::fs::read_to_string(&record).is_ok_and(|r| r == planted);
        assert_eq!(kept, linked, "{t}");
        if linked {
            assert_ne!(o.status.code(), Some(0), "{t}");
            assert!(t.contains("is a link"), "{t}");
            assert_eq!(names(&dir), [".consult.pending-01.json", "handoffs"], "{t}");
            assert!(names(&dir.join("handoffs")).is_empty(), "{t}");
        }
    }
}

fn assert_work_record(e: &Env, swapped: &str, what: &str) {
    let work = e.checked(swapped, "work");
    let runs: Vec<String> = names(&work)
        .into_iter()
        .filter(|n| n.starts_with("01-"))
        .collect();
    assert_eq!(runs.len(), 1, "{what}: {:?}", names(&work));
    let run = work.join(&runs[0]);
    let rec = json(&run.join("run.json"));
    assert_eq!(rec["status"], "done", "{what}: {rec:#}");
    let own = names(&run);
    for f in ["brief.md", "events.jsonl", "report.md"] {
        assert!(own.contains(&f.to_string()), "{what}: {own:?}");
    }
}

#[test]
fn a_work_run_keeps_its_record_when_a_directory_is_swapped() {
    for swapped in ["", "work"] {
        for (at, detach) in [
            ("run-started", false),
            ("turn", false),
            ("background-started", true),
            ("turn", true),
        ] {
            let e = setup("work");
            let what = format!("work, '{swapped}' at {at}, detached: {detach}");
            let brief = e.work.join("brief.md").to_string_lossy().to_string();
            let mut args = vec![
                "work",
                "--task",
                "t",
                "--brief",
                &brief,
                "--provider",
                "ZAI-claude",
            ];
            if detach {
                args.push("--detach");
            }
            let o = e.c3(&args, swapped, at);
            assert_eq!(o.status.code(), Some(0), "{what}: {}", text(&o));
            if detach {
                let work = e.checked(swapped, "work");
                let done = || {
                    names(&work)
                        .iter()
                        .any(|n| json(&work.join(n).join("run.json"))["ended"].is_string())
                };
                let end = Instant::now() + Duration::from_secs(90);
                while !done() && Instant::now() < end {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            e.assert_nothing_elsewhere(swapped, &what);
            assert_work_record(&e, swapped, &what);
        }
    }
}

/// `c3 work --wait` keeps looking into the directory it began with: when `work/` is renamed away
/// while it waits, it still sees the run end there.
#[test]
fn a_wait_for_a_work_run_keeps_its_directory() {
    let e = setup("wait");
    let fake = e.work.join("fake-claude.sh");
    let slow = std::fs::read_to_string(&fake)
        .unwrap()
        .replace("cat >/dev/null\n", "cat >/dev/null\nsleep 5\n");
    script(&fake, &slow);
    let brief = e.work.join("brief.md").to_string_lossy().to_string();
    let args = [
        "work",
        "--task",
        "t",
        "--brief",
        &brief,
        "--provider",
        "ZAI-claude",
        "--detach",
    ];
    let o = e.c3(&args, "work", "no-point");
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let work = e.dir("work");
    let args = ["work", "--task", "t", "--wait", "--id", "01-"];
    let waited = std::thread::scope(|s| {
        let w = s.spawn(|| e.c3(&args, "work", "no-point"));
        std::thread::sleep(Duration::from_millis(1500));
        std::fs::rename(&work, e.checked("work", "work")).unwrap();
        w.join().unwrap()
    });
    let said = text(&waited);
    assert_eq!(waited.status.code(), Some(0), "{said}");
    assert!(said.contains("01-") && said.contains("done"), "{said}");
}

/// A run that starts while `c3 work --wait` waits is waited for too, and when its record goes away
/// the wait ends with an error, not with the good end of the first run.
#[test]
fn a_wait_says_when_a_later_runs_record_is_gone() {
    let e = setup("wait-later");
    // the workers answer only when the test lets them, and are gone before its folder is
    let fake = e.work.join("fake-claude.sh");
    let go = e.work.join("go");
    let held = std::fs::read_to_string(&fake).unwrap().replace(
        "cat >/dev/null\n",
        &format!(
            "cat >/dev/null\ni=0\nwhile [ ! -e '{}' ] && [ $i -lt 600 ]; do sleep 0.2; i=$((i+1)); done\n",
            go.display()
        ),
    );
    script(&fake, &held);
    let brief = e.work.join("brief.md").to_string_lossy().to_string();
    let start = |scope: &str| {
        let args = [
            "work",
            "--task",
            "t",
            "--brief",
            &brief,
            "--provider",
            "ZAI-claude",
            "--detach",
            "--isolate",
            "--scope",
            scope,
        ];
        let o = e.c3(&args, "", "none");
        assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    };
    start("a/**");
    let work = e.dir("work");
    let args = ["work", "--task", "t", "--wait"];
    let waited = std::thread::scope(|s| {
        let w = s.spawn(|| e.c3(&args, "", "none"));
        std::thread::sleep(Duration::from_millis(1500));
        start("b/**");
        std::thread::sleep(Duration::from_millis(5000));
        let later = names(&work)
            .into_iter()
            .find(|n| n.starts_with("02-"))
            .unwrap();
        std::fs::rename(work.join(&later), e.work.join("moved-away")).unwrap();
        w.join().unwrap()
    });
    // the background processes: a final record is not their end, and the test's folder goes when it
    // returns
    let owner = |d: &Path| json(&d.join("run.json"))["pid"].as_i64().expect("a pid");
    let first = names(&work).into_iter().find(|n| n.starts_with("01-"));
    let first = work.join(first.unwrap());
    let owners = [owner(&first), owner(&e.work.join("moved-away"))];
    std::fs::write(&go, "").unwrap();
    let runs = |pid: &i64| {
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .is_ok_and(|s| !s.rsplit(')').next().unwrap_or("").starts_with(" Z"))
    };
    let until = std::time::Instant::now() + Duration::from_secs(60);
    while owners.iter().any(runs) {
        assert!(std::time::Instant::now() < until, "a worker did not end");
        std::thread::sleep(Duration::from_millis(200));
    }
    let said = text(&waited);
    assert_eq!(waited.status.code(), Some(1), "{said}");
    assert!(said.contains("waiting for 1 work run "), "{said}");
    assert!(said.contains("02-") && said.contains("not in"), "{said}");
}
