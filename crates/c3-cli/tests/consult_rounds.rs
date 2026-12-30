//! (0.4.0) Consultations and panels end to end through the real `c3` binary against a fake codex
//! whose behaviour each test sets per model: one draw per detached run, seats that fall out before a
//! reply, what the end of a panel says, cancelling.
//!
//! Unix only (the fake is a shell script). Nothing reaches a real provider or intake.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

/// The fake codex. `modes/<model>.sh` beside it, when there, runs before the reply is written.
const CODEX: &str = r#"#!/bin/sh
case "$*" in
*--version*)
  # once: what happens to the machine while a run is being started
  if mv "${0%/*}/at-version.sh" "${0%/*}/at-version.now" 2>/dev/null; then . "${0%/*}/at-version.now" >&2; fi
  echo 'codex-cli 0.155.1-fake'; exit 0;;
"login status"*) echo 'Logged in using ChatGPT' >&2; exit 0;;
esac
here="${0%/*}"
cat >"$here/last-prompt.txt"
o=""; p=""; id=""
for a in "$@"; do
  [ "$p" = "-o" ] && o="$a"
  [ "$p" = "resume" ] && id="$a"
  p="$a"
done
[ -n "$id" ] || id="$(cat /proc/sys/kernel/random/uuid)"
echo "{\"type\":\"thread.started\",\"thread_id\":\"$id\"}"
echo '{"type":"turn.started"}'
for m in "$here"/modes/*.sh; do
  [ -f "$m" ] || continue
  n="${m##*/}"; n="${n%.sh}"
  for a in "$@"; do
    case "$a" in "$n"|"model=$n"|"model=\"$n\"") . "$m"; break;; esac
  done
done
[ -n "$o" ] && cp "$here/reply.json" "$o"
echo '{"type":"turn.completed","usage":{"input_tokens":1000,"cached_input_tokens":200,"cache_write_input_tokens":0,"output_tokens":300,"reasoning_output_tokens":40}}'
exit 0
"#;

const ADVISE: &str = r#"{"schema_version":"1","verdict":"ADVISE","verdict_reason":"r","reply_markdown":"m","findings":[],"prior_findings":[],"unproven":[],"first_run_checklist":[]}"#;

struct Env {
    work: PathBuf,
    repo: PathBuf,
}

/// A roster of codex custom providers `P1 :: m1`, `P2 :: m2`, ... of one lab each (`extra` is put
/// into the entry of that number), every one an endpoint of its own.
fn setup(tag: &str, count: usize, extra: &[(usize, &str)]) -> Env {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let work = std::env::temp_dir().join(format!("c3-rounds-{tag}-{}-{nanos}", std::process::id()));
    let repo = work.join("repo");
    for d in [
        "home",
        "userhome",
        "modes",
        "tmp",
        "repo/.collab/t/handoffs",
    ] {
        std::fs::create_dir_all(work.join(d)).unwrap();
    }
    std::fs::write(repo.join("app.txt"), "one\n").unwrap();
    for args in [
        &["init", "-q"][..],
        &["config", "user.email", "t@e.com"],
        &["config", "user.name", "T"],
        &["add", "app.txt"],
        &["commit", "-q", "-m", "init"],
    ] {
        let o = Command::new("git").arg("-C").arg(&repo).args(args).output();
        assert!(o.unwrap().status.success(), "git {args:?}");
    }
    let mut toml = String::from("model = \"m1\"\n");
    let mut entries: Vec<String> = Vec::new();
    for i in 1..=count {
        toml.push_str(&format!(
            "\n[model_providers.P{i}]\nbase_url = \"https://p{i}.example.invalid/v1\"\nenv_key = \"RT_FAKE_KEY\"\nwire_api = \"responses\"\n"
        ));
        let more: String = extra
            .iter()
            .filter(|(n, _)| *n == i)
            .map(|(_, e)| format!(",{e}"))
            .collect();
        entries.push(format!(
            r#"{{"provider":"P{i}","model":"m{i}","lab":"lab-{i}"{more}}}"#
        ));
    }
    std::fs::write(work.join("home/config.toml"), toml).unwrap();
    std::fs::write(work.join("reply.json"), ADVISE).unwrap();
    std::fs::write(
        work.join("roster.json"),
        format!(
            r#"{{"roster_version":1,"reviewers":[{}]}}"#,
            entries.join(",")
        ),
    )
    .unwrap();
    let fake = work.join("fake-codex.sh");
    std::fs::write(&fake, CODEX).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    Env { work, repo }
}

impl Env {
    /// What the fake does for `model` before it would reply.
    fn mode(&self, model: &str, sh: &str) {
        std::fs::write(self.work.join("modes").join(format!("{model}.sh")), sh).unwrap();
    }

    fn cmd(&self, args: &[&str]) -> Command {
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
        cmd.current_dir(&self.repo)
            .env("CODEX_HOME", self.work.join("home"))
            .env("HOME", self.work.join("userhome"))
            .env("TMPDIR", self.work.join("tmp"))
            .env("CODEX_CONSULT_EXE", self.work.join("fake-codex.sh"))
            .env("CODEX_CONSULT_ROSTER", self.work.join("roster.json"))
            .env("CODEX_CONSULT_HEALTH", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_TELEMETRY_HUB", "http://127.0.0.1:9/T")
            .env("C3_PRIORS", "off")
            .env("CODEX_CONSULT_TEST_MODE", "1")
            .env("RT_FAKE_KEY", "fake-key")
            .args(args)
            .stdin(Stdio::null());
        // the made-up endpoints declare no effort values of their own
        if args[0] == "consult"
            && !["--status", "--wait", "--cancel", "--prune"]
                .iter()
                .any(|q| args.contains(q))
        {
            cmd.args(["--native-effort", "high"]);
        }
        cmd
    }

    fn c3(&self, args: &[&str]) -> (Option<i32>, String) {
        let o = self.cmd(args).output().expect("run c3");
        (o.status.code(), text(&o))
    }

    fn task(&self, task: &str) -> PathBuf {
        self.repo.join(".collab").join(task)
    }

    fn consults(&self, task: &str) -> Vec<Value> {
        json(&self.task(task).join("sessions.json"))["codex"]["consults"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    /// The one status record of `task`'s detached run.
    fn status(&self, task: &str) -> Value {
        let mut found: Vec<PathBuf> = std::fs::read_dir(self.task(task))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let n = p.file_name().unwrap().to_string_lossy().to_string();
                n.starts_with(".consult.detached-") && n.ends_with(".status.json")
            })
            .collect();
        assert_eq!(found.len(), 1, "{found:?}");
        json(&found.remove(0))
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.work);
        }
    }
}

fn json(p: &Path) -> Value {
    std::fs::read_to_string(p)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// The first line of `t` that contains `what`.
fn line<'a>(t: &'a str, what: &str) -> &'a str {
    t.lines()
        .find(|l| l.contains(what))
        .unwrap_or_else(|| panic!("no line with '{what}':\n{t}"))
}

// One draw per detached run: the start's line, the background's log, the status record and the
// ledger name the same reviewer, with a fixed seed and without one.
#[test]
fn a_detached_bare_run_keeps_the_reviewer_its_start_drew() {
    let e = setup("draw", 6, &[]);
    for (task, seed) in [("a", ""), ("b", ""), ("c", "s1")] {
        let mut args = vec!["consult", "--task", task, "--prompt", "x", "--detach"];
        if !seed.is_empty() {
            args.extend(["--panel-seed", seed]);
        }
        let (code, t) = e.c3(&args);
        assert_eq!(code, Some(0), "{t}");
        let drew = line(&t, "roster: routed bare default").to_string();
        let (code, w) = e.c3(&["consult", "--task", task, "--wait"]);
        assert_eq!(code, Some(0), "{w}");
        let s = e.status(task);
        let log = std::fs::read_to_string(s["log"].as_str().unwrap()).unwrap();
        assert!(log.contains(&drew), "start: {drew}\nlog:\n{log}");
        let ran = s["members"][0]["lineage"].as_str().unwrap().to_string();
        assert!(drew.contains(&format!("picked {ran} (")), "{drew} / {ran}");
        assert!(t.contains(&format!("a single run of {ran} (")), "{t}");
        let c = e.consults(task);
        let r = &c[0]["reviewer"];
        assert!(
            ran.starts_with(&format!(
                "{} :: {}",
                r["provider"].as_str().unwrap(),
                r["model"].as_str().unwrap()
            )),
            "{ran} / {r}"
        );
    }
}

// The same for a panel, although the roster has many more entries by the time the background runs: it
// seats the reviewers the start announced, in their order, with the start's draw record.
#[test]
fn a_detached_panel_keeps_the_seats_its_start_drew() {
    let e = setup("draw-panel", 6, &[]);
    let file = e.work.join("roster.json");
    let mut roster = json(&file);
    let rows = roster["reviewers"].as_array_mut().unwrap();
    for i in 0..40 {
        let mut r = rows[0].clone();
        r["model"] = format!("later-{i}").into();
        r["lab"] = format!("later-{i}").into();
        rows.push(r);
    }
    let args = [
        "consult",
        "--task",
        "a",
        "--prompt",
        "x",
        "--panel",
        "--panel-size",
        "3",
        "--detach",
    ];
    let race = format!("background-started|write:{}|{roster}", file.display());
    let o = e
        .cmd(&args)
        .env("CODEX_CONSULT_TEST_CONTAIN_RACE", race)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let (code, w) = e.c3(&["consult", "--task", "a", "--wait"]);
    assert_eq!(code, Some(0), "{w}");
    let now = json(&file)["reviewers"].as_array().unwrap().len();
    assert_eq!(now, 46, "the roster was not exchanged");
    let got = e.consults("a");
    assert_eq!(got.len(), 3);
    for c in &got {
        assert_eq!(
            c["panel"]["routing"]["eligible"].as_array().unwrap().len(),
            6,
            "{c}"
        );
        assert!(c["reviewer"]["model"].as_str().unwrap().starts_with('m'));
    }
}

/// Arguments of a panel of `task`.
fn panel<'a>(task: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
    let mut v = vec!["consult", "--task", task, "--prompt", "x", "--panel"];
    v.extend_from_slice(extra);
    v
}

/// The fake's turn that its provider turns away before a reply.
const TURNED_AWAY: &str = r#"echo '{"type":"error","message":"402 Payment Required: usage balance exhausted"}'
echo '{"type":"turn.failed","error":{"message":"402 Payment Required: usage balance exhausted"}}'
exit 1
"#;

// A seat whose provider turns the turn away before any reply goes to the next reviewer of the draw.
#[test]
fn a_seat_turned_away_before_a_reply_is_filled_from_the_reserve() {
    let e = setup("reserve", 4, &[]);
    e.mode("m1", TURNED_AWAY);
    // requests an earlier run left behind: one for the substitute, one that appears later
    std::fs::create_dir_all(e.task("a")).unwrap();
    std::fs::write(e.task("a").join(".consult.cancel-03"), "deadbeef").unwrap();
    let late = e.task("a").join(".consult.cancel-02");
    e.mode(
        "m2",
        &format!("printf deadbeef >'{}'; sleep 1", late.display()),
    );
    let args = panel("a", &["--panel-size", "2", "--panel-order", "roster"]);
    let (code, t) = e.c3(&args);
    assert_eq!(code, Some(0), "{t}");
    assert!(!t.contains("cancelled"), "{t}");
    let l = line(&t, "re-seating as seat 3: P3 :: m3");
    assert!(
        l.contains("turned away before a reply: failed: codex exit 1 - 402"),
        "{l}"
    );
    assert!(line(&t, "replaced by P3 :: m3").contains("P1 :: m1"), "{t}");
    assert!(!t.contains("panel incomplete"), "{t}");
    let c = e.consults("a");
    assert_eq!(c.len(), 3);
    assert_eq!(
        c.iter()
            .filter(|c| c["bridge_outcome"] == "usable reply")
            .count(),
        2
    );
}

// A substitute that is turned away as well is shown as replaced; the panel is complete.
#[test]
fn a_seat_filled_twice_is_no_incomplete_panel() {
    let e = setup("twice", 4, &[]);
    e.mode("m1", TURNED_AWAY);
    e.mode("m3", TURNED_AWAY);
    let args = panel("a", &["--panel-size", "2", "--panel-order", "roster"]);
    let (code, t) = e.c3(&args);
    assert_eq!(code, Some(0), "{t}");
    assert!(line(&t, "replaced by P3 :: m3").contains("P1 :: m1"), "{t}");
    assert!(line(&t, "replaced by P4 :: m4").contains("P3 :: m3"), "{t}");
    assert!(!t.contains("panel incomplete"), "{t}");
}

// A reviewer whose protected reserve is reached between the start and the background is not started:
// its seat goes to the reserve, past another one that is held.
#[test]
fn a_reserve_reached_after_the_start_is_not_spent() {
    let plan = r#""plan":"zaiplan""#;
    let e = setup("held", 4, &[(1, plan), (3, plan)]);
    let o = e
        .cmd(&["budget", "set", "zaiplan", "--window", "week"])
        .args(["--used", "97%", "--resets", "2099-01-01T00:00:00Z"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    let file = e.work.join("roster.json");
    let mut roster = json(&file);
    for i in [0, 2] {
        roster["reviewers"][i]["ext"] = serde_json::json!({"reserve_percent": 15});
    }
    let race = format!("background-started|write:{}|{roster}", file.display());
    let more = ["--panel-size", "2", "--panel-order", "roster", "--detach"];
    let o = e
        .cmd(&panel("a", &more))
        .env("CODEX_CONSULT_TEST_CONTAIN_RACE", race)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let (code, w) = e.c3(&["consult", "--task", "a", "--wait"]);
    assert_eq!(code, Some(0), "{w}");
    assert!(line(&w, "replaced by P4 :: m4").contains("P1 :: m1"), "{w}");
    let ran: Vec<Value> = e
        .consults("a")
        .iter()
        .map(|c| c["reviewer"]["model"].clone())
        .collect();
    assert_eq!(ran.len(), 2, "{ran:?}");
    assert!(ran.contains(&"m2".into()) && ran.contains(&"m4".into()));
}

// A required reviewer near the end of its window is named before it starts.
#[test]
fn a_required_reviewer_low_on_quota_is_named_before_the_start() {
    let e = setup("low", 2, &[]);
    e.mode("m1", &SPENDS.replace("95.0", "85.0").replace("sleep 3", ""));
    let (code, t) = e.c3(&[
        "consult",
        "--task",
        "t",
        "--provider",
        "P1",
        "--prompt",
        "x",
    ]);
    assert_eq!(code, Some(0), "{t}");
    let (code, t) = e.c3(&panel("t", &["--require", "#1", "--panel-all"]));
    assert_eq!(code, Some(0), "{t}");
    let l = line(&t, "is likely to be cut before it answers");
    assert!(l.contains("low quota: 5-hour window 85 %"), "{l}");
    assert!(t.find(l) < t.find("panel member"), "{t}");
}

// Without a reserve the panel ends incomplete: the lost seat is named, the exit is 0 because one
// member answered - and 5 when the lost one was required, whose failure stops nobody.
#[test]
fn a_lost_seat_is_named_and_a_required_one_stops_nobody() {
    let e = setup("lost", 3, &[]);
    e.mode("m1", TURNED_AWAY);
    let (code, t) = e.c3(&panel("a", &["--panel-size", "3"]));
    assert_eq!(code, Some(0), "{t}");
    line(
        &t,
        "WARNING: panel incomplete - no usable reply from P1 :: m1",
    );

    // (P1 is known to be out now; P2 is turned away for the first time)
    e.mode("m2", TURNED_AWAY);
    let more = [
        "--panel-size",
        "2",
        "--require",
        "#2",
        "--panel-concurrency",
        "1",
    ];
    let (code, t) = e.c3(&panel("b", &more));
    assert_eq!(code, Some(5), "{t}");
    line(
        &t,
        "required member without a usable reply: P2 :: m2 - exit 5",
    );
    assert_eq!(e.consults("b").len(), 2, "{t}");
}

// A reviewer whose availability check reaches no answer: seated only when no checked one is left.
#[test]
fn an_unchecked_reviewer_is_seated_last() {
    let e = setup("unchecked", 2, &[]);
    let file = e.work.join("roster.json");
    let mut r = json(&file);
    let mut odd = r["reviewers"][0].clone();
    for (k, v) in [
        ("provider", "agy"),
        ("model", "g1"),
        ("lab", "lab-g"),
        ("engine", "agy"),
    ] {
        odd[k] = v.into();
    }
    r["reviewers"].as_array_mut().unwrap().insert(0, odd);
    std::fs::write(&file, r.to_string()).unwrap();
    let agy = e.work.join("fake-agy.sh");
    std::fs::write(&agy, "#!/bin/sh\nsleep 30\n").unwrap();
    std::fs::set_permissions(&agy, std::fs::Permissions::from_mode(0o755)).unwrap();
    let run = |size: &str| {
        let o = e
            .cmd(&panel("a", &["--panel-size", size, "--dry-run"]))
            .env("CODEX_CONSULT_AGY_EXE", &agy)
            .env("CODEX_CONSULT_TEST_LOGIN_TIMEOUT", "1")
            .output()
            .unwrap();
        text(&o)
    };
    let t = run("2");
    assert!(line(&t, "#1 agy :: g1").contains("skipped: "), "{t}");
    let t = run("3");
    let l = line(&t, "#1 agy :: g1");
    assert!(
        l.contains("member, n=") && l.contains("seated unchecked"),
        "{t}"
    );
}

// In a fork panel a member without an earlier thread starts a new one; the plan says so, and its
// last line names who would not run.
#[test]
fn a_fork_panel_starts_a_new_thread_where_nothing_can_be_forked() {
    let e = setup("fork", 2, &[]);
    let (code, t) = e.c3(&[
        "consult",
        "--task",
        "a",
        "--prompt",
        "x",
        "--provider",
        "P1",
        "--model",
        "m1",
    ]);
    assert_eq!(code, Some(0), "{t}");
    let args = ["--panel-size", "2", "--mode", "fork", "--require", "#2"];
    let mut dry = args.to_vec();
    dry.push("--dry-run");
    let (code, t) = e.c3(&panel("a", &dry));
    assert_eq!(code, Some(0), "{t}");
    let why = "new thread - no earlier thread of it in this task";
    assert!(line(&t, "#2 P2 :: m2").contains(why), "{t}");
    assert!(!line(&t, "#1 P1 :: m1").contains(why), "{t}");
    line(&t, "every seat of this plan would run");
    let (code, t) = e.c3(&panel("a", &args));
    assert_eq!(code, Some(0), "{t}");
    let c = e.consults("a");
    let mode = |p: &str| {
        c.iter()
            .rev()
            .find(|c| c["reviewer"]["provider"] == p)
            .unwrap()["mode"]
            .clone()
    };
    assert_eq!((mode("P1"), mode("P2")), ("fork".into(), "new".into()));
}

// `--require <label>` leaves the label's on-request entry out; alone it is refused.
#[test]
fn a_required_label_does_not_seat_an_on_request_entry() {
    let e = setup("onreq", 3, &[(2, r#""ext":{"c3":{},"on_request":true}"#)]);
    let file = e.work.join("roster.json");
    let mut r = json(&file);
    r["reviewers"][1]["provider"] = "P1".into();
    std::fs::write(&file, r.to_string()).unwrap();
    let dry = ["--panel-size", "1", "--dry-run", "--require"];
    let with = |what: &'static str| {
        let mut a = dry.to_vec();
        a.push(what);
        e.c3(&panel("a", &a))
    };
    let (code, t) = with("P1");
    assert_eq!(code, Some(0), "{t}");
    assert!(line(&t, "#1 P1 :: m1").contains("member"), "{t}");
    assert!(line(&t, "#2 P1 :: m2").contains("on request only"), "{t}");
    let (_, t) = with("#2");
    assert!(line(&t, "#2 P1 :: m2").contains("member"), "{t}");
    r["reviewers"].as_array_mut().unwrap().remove(0);
    std::fs::write(&file, r.to_string()).unwrap();
    let (code, t) = with("P1");
    assert_eq!(code, Some(1), "{t}");
    assert!(
        t.contains("'P1' names only entries that run on request"),
        "{t}"
    );
}

// A brief that names a range, a reviewer without a shell, no `--diff`: the patch is attached and
// said once; a refusal spells the flags as the binary takes them.
#[test]
fn a_range_a_reviewer_cannot_read_is_attached_as_a_patch() {
    let e = setup("range", 1, &[]);
    std::fs::write(e.repo.join("app.txt"), "two\n").unwrap();
    let o = Command::new("git")
        .arg("-C")
        .arg(&e.repo)
        .args(["commit", "-qam", "two"])
        .output();
    assert!(o.unwrap().status.success());
    std::fs::write(
        e.work.join("roster.json"),
        r#"{"roster_version":1,"reviewers":[{"provider":"Z","engine":"claude","model":"glm-5.3","auth":"endpoint","endpoint":{"base_url":"https://api.z.ai/api/anthropic","env_key":"RT_FAKE_KEY"}}]}"#,
    )
    .unwrap();
    let claude = e.work.join("fake-claude.sh");
    std::fs::write(&claude, "#!/bin/sh\necho '2.1.300 (Claude Code)'\n").unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    let run = |prompt: &str, more: &[&str]| {
        let mut a = vec![
            "consult",
            "--task",
            "a",
            "--provider",
            "Z",
            "--model",
            "glm-5.3",
        ];
        a.extend(["--prompt", prompt]);
        a.extend_from_slice(more);
        let o = e
            .cmd(&a)
            .env("CODEX_CONSULT_CLAUDE_EXE", &claude)
            .output()
            .unwrap();
        text(&o)
    };
    let t = run("Review HEAD~1..HEAD.", &["--dry-run"]);
    assert_eq!(
        t.matches("HEAD~1..HEAD is attached as a patch file")
            .count(),
        1,
        "{t}"
    );
    assert!(!t.contains("has no shell to run git: pass"), "{t}");
    let t = run("Review gone/x..HEAD.", &["--dry-run"]);
    assert!(t.contains("pass --diff gone/x..HEAD so the change"), "{t}");
    // a range whose patch would be empty is said, and refuses nothing nobody asked for
    std::fs::create_dir_all(e.repo.join(".c3")).unwrap();
    std::fs::write(e.repo.join(".c3/CONTEXT.md"), "x\n").unwrap();
    for args in [
        &["add", "-f", ".c3/CONTEXT.md"][..],
        &["commit", "-qm", "own"],
    ] {
        let o = Command::new("git")
            .arg("-C")
            .arg(&e.repo)
            .args(args)
            .status();
        assert!(o.unwrap().success());
    }
    let t = run("Review HEAD~1..HEAD.", &["--dry-run"]);
    assert!(
        t.contains("the range HEAD~1..HEAD the brief names is not attached as a patch: "),
        "{t}"
    );
    assert!(!t.contains("nothing was started"), "{t}");
    let t = run("x", &["--dry-run", "--mode", "fork", "--thread", "nope"]);
    assert!(!t.contains("-Mode"), "{t}");
}

/// The recovery records of a task, by file name.
fn pending(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with(".consult.pending"))
        .collect()
}

/// The temporary output files of the runs' turns.
fn temp_files(e: &Env) -> usize {
    std::fs::read_dir(e.work.join("tmp"))
        .unwrap()
        .flatten()
        .filter(|f| {
            f.file_name()
                .to_string_lossy()
                .starts_with("codex-consult-")
        })
        .count()
}

/// Look every 100 ms, at most 60 s, until `there` is true.
fn wait_for(what: &str, mut there: impl FnMut() -> bool) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !there() {
        assert!(std::time::Instant::now() < until, "never: {what}");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

fn worktrees(e: &Env) -> usize {
    let o = Command::new("git")
        .arg("-C")
        .arg(&e.repo)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .unwrap();
    text(&o).matches("c3-kimi-wt-").count()
}

/// What git itself does while it makes a worktree: a prune passes over a locked one.
fn lock(e: &Env, tree: &str) {
    let o = Command::new("git")
        .arg("-C")
        .arg(&e.repo)
        .args(["worktree", "lock", tree])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
}

const HANGS: &str = "echo $$ >\"$here/hangs-$n.pid\"; sleep 120";

fn hangs(e: &Env, model: &str) -> bool {
    e.work.join(format!("hangs-{model}.pid")).exists()
}

// `--cancel` ends a detached run that reads a revision: its processes, its reservation and its
// throwaway worktree go, the record says `cancelled`, and the next run of the task starts.
#[test]
fn a_cancelled_run_leaves_nothing_behind() {
    let e = setup("cancel", 1, &[]);
    e.mode("m1", HANGS);
    let (code, t) = e.c3(&[
        "consult", "--task", "t", "--prompt", "x", "--rev", "HEAD", "--detach",
    ]);
    assert_eq!(code, Some(0), "{t}");
    wait_for("the engine turn", || hangs(&e, "m1"));
    let id = e.status("t")["id8"].as_str().unwrap().to_string();
    let log = std::fs::read_to_string(e.status("t")["log"].as_str().unwrap()).unwrap();
    assert!(
        line(&log, "preparing: worktree").starts_with("phase       : 20"),
        "{log}"
    );
    assert_eq!(worktrees(&e), 1);
    let record = pending(&e.task("t"));
    assert_eq!(record.len(), 1, "{record:?}");
    let named = json(&e.task("t").join(&record[0]))["worktree"].clone();
    assert!(Path::new(named.as_str().unwrap()).is_dir(), "{named}");
    lock(&e, named.as_str().unwrap());

    let (code, t) = e.c3(&["consult", "--task", "t", "--cancel", "--id", &id]);
    assert_eq!(code, Some(0), "{t}");
    assert!(t.contains("removed its throwaway worktree"), "{t}");
    assert!(
        t.contains(&format!("detached run {id} is cancelled.")),
        "{t}"
    );
    assert_eq!(worktrees(&e), 0);
    assert!(pending(&e.task("t")).is_empty());
    let s = e.status("t");
    assert_eq!(s["members"][0]["state"], "cancelled", "{s}");
    assert!(s["death"].is_null(), "{s}");
    let (code, t) = e.c3(&["consult", "--task", "t", "--status"]);
    assert_eq!(code, Some(1), "{t}");
    assert!(t.contains("cancelled by the operator at 20"), "{t}");
    // a second time there is nothing to cancel
    let (code, t) = e.c3(&["consult", "--task", "t", "--cancel", "--id", &id]);
    assert_eq!(code, Some(1), "{t}");
    assert!(t.contains("has already ended"), "{t}");
    e.mode("m1", "");
    let (code, t) = e.c3(&["consult", "--task", "t", "--prompt", "x"]);
    assert_eq!(code, Some(0), "{t}");
}

// A member that waits for its place, and one whose turn runs, are cancelled one by one; the others
// go on and the panel ends in order.
#[test]
fn a_member_is_cancelled_waiting_or_running() {
    let e = setup("cancel-member", 3, &[]);
    e.mode("m1", HANGS);
    let (code, t) = e.c3(&[
        "consult",
        "--task",
        "t",
        "--prompt",
        "x",
        "--panel",
        "--panel-all",
        "--panel-order",
        "roster",
        "--panel-concurrency",
        "1",
        "--detach",
    ]);
    assert_eq!(code, Some(0), "{t}");
    wait_for("the first member's turn", || hangs(&e, "m1"));
    let s = e.status("t");
    let id = s["id8"].as_str().unwrap().to_string();
    let nn = |i: usize| s["members"][i]["handoff"].as_str().unwrap().to_string();
    assert_eq!(s["members"][1]["state"], "pending", "{s}");
    let cancel = |nn: &str| {
        e.c3(&[
            "consult", "--task", "t", "--cancel", "--id", &id, "--member", nn,
        ])
    };
    let (code, t) = cancel(&nn(1));
    assert_eq!(code, Some(0), "{t}");
    let (code, t) = cancel(&nn(0));
    assert_eq!(code, Some(0), "{t}");
    let (code, w) = e.c3(&["consult", "--task", "t", "--wait"]);
    assert_eq!(code, Some(0), "{w}");
    let s = e.status("t");
    let states: Vec<&str> = (0..3)
        .map(|i| s["members"][i]["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["cancelled", "cancelled", "usable"], "{w}");
    assert!(pending(&e.task("t")).is_empty());
    assert_eq!(e.consults("t").len(), 1);
    let (code, t) = cancel("77");
    assert_eq!(code, Some(1), "{t}");
}

// A background that was killed leaves its worktree; the next run of the task removes it with the
// record, and `--status --prune` does so too. The report of a run that prepares does not call it running.
#[test]
fn a_dead_runs_worktree_goes_with_its_record() {
    for prune in [false, true] {
        let e = setup("dead", 1, &[]);
        e.mode("m1", HANGS);
        let start = ["consult", "--task", "t", "--prompt", "x", "--rev", "HEAD"];
        let (code, t) = e.c3(&[&start[..], &["--detach"]].concat());
        assert_eq!(code, Some(0), "{t}");
        wait_for("the engine turn", || hangs(&e, "m1"));
        let engine = std::fs::read_to_string(e.work.join("hangs-m1.pid")).unwrap();
        let bridge = e.status("t")["pid"].to_string();
        for pid in [bridge.as_str(), engine.trim()] {
            assert!(Command::new("kill")
                .args(["-9", pid])
                .status()
                .unwrap()
                .success());
        }
        let gone = |pid: &str| {
            !std::fs::read_to_string(format!("/proc/{pid}/stat"))
                .is_ok_and(|s| !s.rsplit(')').next().unwrap_or("").starts_with(" Z"))
        };
        wait_for("both ended", || gone(&bridge) && gone(engine.trim()));
        assert_eq!(worktrees(&e), 1);
        if prune {
            // its directory is gone, its locked registration is not
            let record = e.task("t").join(&pending(&e.task("t"))[0]);
            let tree = json(&record)["worktree"].as_str().unwrap().to_string();
            lock(&e, &tree);
            std::fs::remove_dir_all(&tree).unwrap();
        }
        e.mode("m1", "");
        let args: &[&str] = if prune {
            &["consult", "--task", "t", "--status", "--prune"]
        } else {
            &start
        };
        let (_, t) = e.c3(args);
        assert!(t.contains("removed its throwaway worktree"), "{t}");
        assert_eq!(worktrees(&e), 0, "{t}");
    }
}

fn end(pid: &str) {
    let k = Command::new("kill").args(["-9", pid]).status().unwrap();
    assert!(k.success());
    let stat = format!("/proc/{pid}/stat");
    wait_for("its end", || {
        !std::fs::read_to_string(&stat)
            .is_ok_and(|s| !s.rsplit(')').next().unwrap_or("").starts_with(" Z"))
    });
}

// The background dies and its reviewer does not: the reviewer keeps its worktree and the run its
// record - at a prune, at `doctor --fix`, at a cancel and at the next start - until it is gone.
#[test]
fn a_live_reviewer_keeps_the_worktree_of_its_dead_run() {
    let e = setup("orphan", 1, &[]);
    e.mode("m1", HANGS);
    let start = ["consult", "--task", "t", "--prompt", "x", "--rev", "HEAD"];
    let (code, t) = e.c3(&[&start[..], &["--detach"]].concat());
    assert_eq!(code, Some(0), "{t}");
    wait_for("the engine turn", || hangs(&e, "m1"));
    let engine = std::fs::read_to_string(e.work.join("hangs-m1.pid")).unwrap();
    end(&e.status("t")["pid"].to_string());
    let prune = ["consult", "--task", "t", "--status", "--prune"];
    let (_, t) = e.c3(&prune);
    assert!(t.contains("is still running"), "{t}");
    assert_eq!(worktrees(&e), 1, "{t}");
    let (_, t) = e.c3(&["doctor", "--fix"]);
    assert_eq!(worktrees(&e), 1, "{t}");
    let id = e.status("t")["id8"].as_str().unwrap().to_string();
    let (code, t) = e.c3(&["consult", "--task", "t", "--cancel", "--id", &id]);
    assert_eq!(code, Some(1), "{t}");
    assert!(t.contains("is not cancelled in full"), "{t}");
    let status = || e.c3(&["consult", "--task", "t", "--status"]).1;
    assert!(status().contains("not cancelled in full"), "{}", status());
    let (code, t) = e.c3(&start);
    assert_eq!(code, Some(1), "{t}");
    assert_eq!(worktrees(&e), 1, "{t}");
    assert_eq!(pending(&e.task("t")).len(), 1);
    end(engine.trim());
    let (_, t) = e.c3(&prune);
    assert!(t.contains("removed its throwaway worktree"), "{t}");
    assert!(
        status().contains("cancelled by the operator at 20"),
        "{}",
        status()
    );
    assert_eq!(worktrees(&e), 0, "{t}");
    e.mode("m1", "");
    let (code, t) = e.c3(&start);
    assert_eq!(code, Some(0), "{t}");
    assert!(pending(&e.task("t")).is_empty());
}

// A turn that was stopped and left a process: the reply is recorded, but the files that process may
// write to and the worktree it runs in wait for the next run after its end.
#[test]
fn a_survivor_keeps_the_files_and_the_worktree() {
    let e = setup("survivor", 1, &[]);
    let secret = format!("ghp_{}", "a1B2c3D4".repeat(5));
    e.mode(
        "m1",
        &format!("echo '{{\"type\":\"x\",\"t\":\"{secret}\"}}'; sleep 120"),
    );
    let mut left = Command::new("sleep").arg("120").spawn().unwrap();
    let start = ["consult", "--task", "t", "--prompt", "x", "--rev", "HEAD"];
    let o = e
        .cmd(&[&start[..], &["--timeout-sec", "3"]].concat())
        .env("CODEX_CONSULT_TEST_SURVIVORS", left.id().to_string())
        .output()
        .unwrap();
    let t = text(&o);
    assert_ne!(o.status.code(), Some(0), "{t}");
    assert_eq!(e.consults("t").len(), 1, "{t}");
    let handoffs = e.task("t").join("handoffs");
    let raw = || {
        std::fs::read_dir(&handoffs)
            .unwrap()
            .flatten()
            .filter(|f| std::fs::read_to_string(f.path()).is_ok_and(|t| t.contains(&secret)))
            .count()
    };
    assert_eq!(worktrees(&e), 1, "{t}");
    assert_eq!(raw(), 1, "{t}");
    let reply = e.consults("t")[0]["reply"].as_str().unwrap().to_string();
    let md = std::fs::read_to_string(e.task("t").join(&reply)).unwrap();
    assert!(md.contains("were not cleaned of secrets"), "{md}");
    let (_, t) = e.c3(&["doctor", "--fix"]);
    assert_eq!(worktrees(&e), 1, "{t}");
    e.mode("m1", "");
    let (code, t) = e.c3(&start);
    assert_eq!(code, Some(1), "{t}");
    assert_eq!((worktrees(&e), raw(), temp_files(&e)), (1, 1, 1), "{t}");
    left.kill().unwrap();
    left.wait().unwrap();
    let (code, t) = e.c3(&start);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!((worktrees(&e), raw(), temp_files(&e)), (0, 0, 0), "{t}");
    assert!(pending(&e.task("t")).is_empty());
}

/// The reviewer makes a directory in its worktree that cannot be emptied.
const LOCKS: &str = "mkdir locked; echo x >locked/f; chmod 555 locked; pwd >\"$here/tree\"; ";

fn unlock(e: &Env) {
    let tree = std::fs::read_to_string(e.work.join("tree")).unwrap();
    let dir = Path::new(tree.trim()).join("locked");
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();
}

// A worktree that cannot be removed: a cancel says so and exits 1, and so again until it can; a run
// that ended keeps a record of it, and the next start removes it.
#[test]
fn a_worktree_that_stays_is_not_forgotten() {
    let start = ["consult", "--task", "t", "--prompt", "x", "--rev", "HEAD"];
    for cancel in [true, false] {
        let e = setup("locked", 1, &[]);
        if cancel {
            e.mode("m1", &format!("{LOCKS}{HANGS}"));
            let (code, t) = e.c3(&[&start[..], &["--detach"]].concat());
            assert_eq!(code, Some(0), "{t}");
            wait_for("the engine turn", || hangs(&e, "m1"));
            let id = e.status("t")["id8"].as_str().unwrap().to_string();
            let (code, t) = e.c3(&["consult", "--task", "t", "--cancel", "--id", &id]);
            assert_eq!(code, Some(1), "{t}");
            assert!(t.contains("was left in place: "), "{t}");
            assert!(t.contains("is not cancelled in full"), "{t}");
        } else {
            e.mode("m1", LOCKS);
            let (code, t) = e.c3(&start);
            assert_eq!(code, Some(0), "{t}");
            // the reply is good: its exit stays, a warning names what is left
            assert!(t.contains("recovery record kept: "), "{t}");
            assert!(
                line(&t, "was left in place: ").starts_with("WARNING: "),
                "{t}"
            );
        }
        assert_eq!((worktrees(&e), pending(&e.task("t")).len()), (1, 1));
        e.mode("m1", "");
        // the next run starts all the same
        let (code, t) = e.c3(&start);
        assert_eq!(code, Some(0), "{t}");
        assert_eq!((worktrees(&e), pending(&e.task("t")).len()), (1, 1), "{t}");
        if !cancel {
            unlock(&e);
        }
        let (_, t) = if cancel {
            let id = e.status("t")["id8"].as_str().unwrap().to_string();
            let again = ["consult", "--task", "t", "--cancel", "--id", &id];
            let (code, t) = e.c3(&again);
            assert_eq!(code, Some(1), "{t}");
            assert!(t.contains("is not cancelled in full"), "{t}");
            unlock(&e);
            let (code, t) = e.c3(&again);
            assert_eq!(code, Some(0), "{t}");
            let (_, s) = e.c3(&["consult", "--task", "t", "--status"]);
            assert!(s.contains("cancelled by the operator at 20"), "{s}");
            let (code, s) = e.c3(&again);
            assert_eq!(code, Some(1), "{s}");
            assert!(s.contains("has already ended"), "{s}");
            (code, t)
        } else {
            e.c3(&start)
        };
        assert!(t.contains("removed its throwaway worktree"), "{t}");
        assert_eq!(worktrees(&e), 0, "{t}");
        let (code, t) = e.c3(&start);
        assert_eq!(code, Some(0), "{t}");
        assert!(pending(&e.task("t")).is_empty(), "{t}");
    }
}

// A cancelled member one of whose files cannot be cleaned: `--cancel` says so and exits 1, and its
// record outlives the panel.
#[test]
fn a_member_that_is_not_released_is_not_reported_cancelled() {
    let e = setup("member-left", 2, &[]);
    e.mode("m1", HANGS);
    let panel = [
        "--panel",
        "--panel-all",
        "--panel-order",
        "roster",
        "--detach",
    ];
    let (code, t) = e.c3(&[&["consult", "--task", "t", "--prompt", "x"][..], &panel].concat());
    assert_eq!(code, Some(0), "{t}");
    wait_for("the first member's turn", || hangs(&e, "m1"));
    let s = e.status("t");
    let nn = s["members"][0]["handoff"].as_str().unwrap().to_string();
    let record = e.task("t").join(format!(".consult.pending-{nn}.json"));
    let reply = json(&record)["reply"].as_str().unwrap().to_string();
    let name = Path::new(&reply).file_stem().unwrap().to_str().unwrap();
    let odd = e.task("t").join(format!("handoffs/{name}.odd"));
    std::os::unix::fs::symlink("/dev/null", &odd).unwrap();
    let id = s["id8"].as_str().unwrap();
    let (code, t) = e.c3(&[
        "consult", "--task", "t", "--cancel", "--id", id, "--member", &nn,
    ]);
    assert_eq!(code, Some(1), "{t}");
    assert!(t.contains("not cancelled in full"), "{t}");
    assert!(t.contains(&format!("{name}.odd")), "{t}");
    let (_, w) = e.c3(&["consult", "--task", "t", "--wait"]);
    assert_eq!(e.status("t")["members"][0]["state"], "cancelled", "{w}");
    assert!(record.exists(), "{w}");
    // the panel is over: `--cancel` tries again until the rest is gone
    let again = || {
        e.c3(&[
            "consult", "--task", "t", "--cancel", "--id", id, "--member", &nn,
        ])
    };
    let (code, t) = again();
    assert_eq!(code, Some(1), "{t}");
    assert!(t.contains(&format!("{name}.odd")), "{t}");
    std::fs::remove_file(&odd).unwrap();
    let (code, t) = again();
    assert_eq!(code, Some(0), "{t}");
    assert!(pending(&e.task("t")).is_empty(), "{t}");
    let s = e.status("t");
    assert_eq!(
        s["members"][0]["outcome"]
            .as_str()
            .map(|o| o.contains("not released")),
        Some(false),
        "{s}"
    );
    e.mode("m1", "");
    let (code, t) = e.c3(&["consult", "--task", "t", "--prompt", "x"]);
    assert_eq!(code, Some(0), "{t}");
    assert!(pending(&e.task("t")).is_empty());
}

// What held a cancelled member back is gone before the panel ends: the panel gives the rest up itself.
#[test]
fn the_end_of_the_panel_releases_a_cancelled_member() {
    let e = setup("member-later", 2, &[]);
    e.mode("m1", HANGS);
    e.mode("m2", HANGS);
    let (code, t) = e.c3(&[
        "consult",
        "--task",
        "t",
        "--prompt",
        "x",
        "--panel",
        "--panel-all",
        "--panel-order",
        "roster",
        "--detach",
    ]);
    assert_eq!(code, Some(0), "{t}");
    wait_for("both turns", || hangs(&e, "m1") && hangs(&e, "m2"));
    let s = e.status("t");
    let nn = |i: usize| s["members"][i]["handoff"].as_str().unwrap();
    let record = e.task("t").join(format!(".consult.pending-{}.json", nn(0)));
    let reply = json(&record)["reply"].as_str().unwrap().to_string();
    let odd = e.task("t").join(reply.replace(".md", ".odd"));
    std::os::unix::fs::symlink("/dev/null", &odd).unwrap();
    let id = s["id8"].as_str().unwrap();
    let cancel = |nn: &str| {
        e.c3(&[
            "consult", "--task", "t", "--cancel", "--id", id, "--member", nn,
        ])
    };
    let (code, t) = cancel(nn(0));
    assert_eq!(code, Some(1), "{t}");
    assert!(record.exists(), "{t}");
    std::fs::remove_file(&odd).unwrap();
    let (code, t) = cancel(nn(1));
    assert_eq!(code, Some(0), "{t}");
    let (_, w) = e.c3(&["consult", "--task", "t", "--wait"]);
    assert!(pending(&e.task("t")).is_empty(), "{w}");
    let s = e.status("t");
    let outcome = s["members"][0]["outcome"].as_str().unwrap();
    assert!(!outcome.contains("not released"), "{s}");
}

// A member that dies while its worktree is being made leaves no worktree behind the panel.
#[test]
fn a_member_that_dies_preparing_leaves_no_worktree() {
    let e = setup("dies-preparing", 2, &[]);
    let hooks = e.work.join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let hook = hooks.join("post-checkout");
    let pid = e.work.join("checkout.pid");
    // the first checkout only
    let sh = format!(
        "#!/bin/sh\nset -C\necho $$ 2>/dev/null >'{}' || exit 0\nexec sleep 120\n",
        pid.display()
    );
    std::fs::write(&hook, sh).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let o = Command::new("git")
        .arg("-C")
        .arg(&e.repo)
        .args(["config", "core.hooksPath", hooks.to_str().unwrap()])
        .output();
    assert!(o.unwrap().status.success());
    let panel = [
        "--panel",
        "--panel-all",
        "--panel-order",
        "roster",
        "--detach",
    ];
    let start = ["consult", "--task", "t", "--prompt", "x", "--rev", "HEAD"];
    let (code, t) = e.c3(&[&start[..], &panel].concat());
    assert_eq!(code, Some(0), "{t}");
    wait_for("the checkout", || {
        std::fs::read_to_string(&pid).is_ok_and(|t| t.ends_with('\n'))
    });
    let path = std::fs::read_link(format!(
        "/proc/{}/cwd",
        std::fs::read_to_string(&pid).unwrap().trim()
    ))
    .unwrap();
    let record = pending(&e.task("t"))
        .iter()
        .map(|n| json(&e.task("t").join(n)))
        .find(|r| r["worktree"].as_str() == path.to_str())
        .expect("a record names the worktree");
    assert_eq!(record["state"], "reserved");
    let member = record["pid"].to_string();
    let signal = |s: &str| {
        let k = Command::new("kill").args([s, &member]).status();
        assert!(k.unwrap().success());
    };
    signal("-STOP");
    end(std::fs::read_to_string(&pid).unwrap().trim());
    std::thread::sleep(std::time::Duration::from_secs(1));
    signal("-9");
    let (_, w) = e.c3(&["consult", "--task", "t", "--wait"]);
    assert_eq!(e.consults("t").len(), 1, "{w}");
    assert_eq!(worktrees(&e), 0, "{w}");
    assert!(pending(&e.task("t")).is_empty(), "{w}");
}

// The start of a detached run with a bare label, and what changes before its background looks: the
// reviewer it announced runs, or nothing does.
#[test]
fn a_detached_run_runs_what_its_start_announced() {
    let e = setup("announced", 1, &[]);
    let two = r#"{"roster_version":1,"reviewers":[{"provider":"P1","model":"m1","lab":"l"},{"provider":"P1","model":"m2","lab":"l"}]}"#;
    std::fs::write(e.work.join("roster.json"), two).unwrap();
    let at_version = |sh: String| std::fs::write(e.work.join("at-version.sh"), sh).unwrap();
    let run = |task: &str, who: &[&str]| {
        let base = ["consult", "--task", task, "--prompt", "x", "--detach"];
        let (code, t) = e.c3(&[&base[..], who].concat());
        assert_eq!(code, Some(0), "{t}");
        assert!(!e.work.join("at-version.sh").exists(), "nothing changed");
        assert!(t.contains("a single run of P1 :: m1"), "{t}");
        e.c3(&["consult", "--task", task, "--wait"])
    };
    at_version(format!(
        "env -u C3_CHILD '{}' roster session only 'P1 :: m2' --project",
        env!("CARGO_BIN_EXE_c3")
    ));
    let (code, w) = run("a", &["--provider", "P1"]);
    assert_eq!(code, Some(0), "{w}");
    assert_eq!(e.consults("a")[0]["reviewer"]["model"], "m1", "{w}");
    let (code, t) = e.c3(&[
        "consult",
        "--task",
        "b",
        "--provider",
        "P1",
        "--prompt",
        "x",
        "--dry-run",
    ]);
    assert_eq!(code, Some(0), "{t}");
    assert!(t.contains("P1 :: m2"), "the session was not changed: {t}");

    // an entry without a model takes the one of the configuration
    let (code, t) = e.c3(&["roster", "session", "clear", "--project"]);
    assert_eq!(code, Some(0), "{t}");
    std::fs::write(
        e.work.join("roster.json"),
        r#"{"roster_version":1,"reviewers":[{"provider":"P1","lab":"l"}]}"#,
    )
    .unwrap();
    let config = e.work.join("home/config.toml");
    at_version(format!(
        "sed -i 's/^model = \"m1\"/model = \"m2\"/' '{}'",
        config.display()
    ));
    let (code, w) = run("c", &[]);
    assert_eq!(code, Some(1), "{w}");
    assert!(w.contains("the start announced P1 :: m1"), "{w}");
    assert!(!e.task("c").join("sessions.json").exists(), "{w}");
    assert!(pending(&e.task("c")).is_empty());
}

// A panel seat that waits: the reviewer the panel announced runs, or nothing does.
#[test]
fn a_waiting_seat_runs_what_the_panel_announced() {
    let e = setup("seat-announced", 2, &[]);
    std::fs::write(
        e.work.join("roster.json"),
        r#"{"roster_version":1,"reviewers":[{"provider":"P2","model":"m2","lab":"l2"},{"provider":"P1","lab":"l1"}]}"#,
    )
    .unwrap();
    let config = e.work.join("home/config.toml");
    e.mode(
        "m2",
        &format!(
            "sed -i 's/^model = \"m1\"/model = \"m9\"/' '{}'",
            config.display()
        ),
    );
    let (_, t) = e.c3(&[
        "consult",
        "--task",
        "t",
        "--prompt",
        "x",
        "--panel",
        "--panel-all",
        "--panel-order",
        "roster",
        "--panel-concurrency",
        "1",
    ]);
    assert!(t.contains("the seat of P1 :: m1 is not usable"), "{t}");
    let ran = e.consults("t");
    assert_eq!(ran.len(), 1, "{t}");
    assert_eq!(ran[0]["reviewer"]["model"], "m2", "{t}");
    assert!(pending(&e.task("t")).is_empty(), "{t}");
}

// What a dead run left goes before a panel reserves its seats, and a record that has to stay keeps its
// name: the seats are numbered past it.
#[test]
fn a_panel_does_not_write_over_a_record_that_stays() {
    let e = setup("panel-left", 1, &[]);
    let dir = e.task("t");
    // a kept record under the number it was moved to
    let left = dir.join(".consult.pending-02.json");
    let old = r#"{"state":"reserved","n":1,"nn":"01","reply":"handoffs/01-codex-reply.md","consult_id":"old","started":"2026-01-01T00:00:00Z","pid":1,"start_time":"2020-01-01T00:00:00Z","host":"","launcher":"","engine":"codex","child_pid":null,"child_start_time":"","survivors":[],"note":""}"#;
    std::fs::write(&left, old).unwrap();
    let odd = dir.join("handoffs/01-codex-reply.odd");
    std::os::unix::fs::symlink("/dev/null", &odd).unwrap();
    let run = panel("t", &["--panel-all"]);
    let (code, t) = e.c3(&run);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!(json(&left)["consult_id"], "old", "{t}");
    let reply = e.consults("t")[0]["reply"].as_str().unwrap().to_string();
    assert!(reply.contains("03-"), "{reply}");
    std::fs::remove_file(&odd).unwrap();
    let (code, t) = e.c3(&run);
    assert_eq!(code, Some(0), "{t}");
    assert!(pending(&dir).is_empty(), "{t}");
}

/// An agy whose first turn is auto-denied a tool and says nothing; the retry on its thread hangs.
const AGY: &str = r#"#!/bin/sh
here="${0%/*}"
[ "$1" = models ] && { printf 'g1\tG1\n'; exit 0; }
case "$*" in *--conversation*) echo $$ >"$here/retry.pid"; exec sleep 120;; esac
cat >/dev/null
id=fbf9a015-d809-4634-ba88-3f215f34e1c1
echo "{\"event\":\"init\",\"conversation_id\":\"$id\",\"init\":{\"model\":\"g1\",\"tools\":[\"run_command\"]}}"
echo "{\"event\":\"result\",\"result\":{\"conversation_id\":\"$id\",\"status\":\"SUCCESS\",\"response\":\"\",\"num_turns\":1,\"denied_actions\":{\"action\":\"command\",\"display_name\":\"RunCommand\"}}}"
echo 'jetski: no output produced - a tool required the "command" permission that headless mode cannot prompt for, so it was auto-denied.' >&2
"#;

// The retry after a denied tool is a turn like the others: the run's record names its process, and
// what its kill left keeps the record.
#[test]
fn a_denial_retry_is_recorded_like_every_turn() {
    let e = setup("denial", 1, &[]);
    let agy = e.work.join("fake-agy.sh");
    std::fs::write(&agy, AGY).unwrap();
    std::fs::set_permissions(&agy, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        e.work.join("roster.json"),
        r#"{"roster_version":1,"reviewers":[{"provider":"agy","model":"g1","lab":"l","engine":"agy"}]}"#,
    )
    .unwrap();
    let mut left = Command::new("sleep").arg("120").spawn().unwrap();
    let start = ["consult", "--task", "t", "--prompt", "x"];
    let run = e
        .cmd(&[&start[..], &["--timeout-sec", "5"]].concat())
        .env("CODEX_CONSULT_AGY_EXE", &agy)
        .env("CODEX_CONSULT_TEST_SURVIVORS", left.id().to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = || std::fs::read_to_string(e.work.join("retry.pid")).unwrap_or_default();
    let named = || {
        let names = pending(&e.task("t"));
        let r = names.first().map(|n| json(&e.task("t").join(n)));
        r.is_some_and(|r| {
            r["child_pid"]
                .as_u64()
                .is_some_and(|c| Ok(c) == pid().trim().parse())
        })
    };
    wait_for("the retry's process in the record", named);
    let t = text(&run.wait_with_output().unwrap());
    let names = pending(&e.task("t"));
    assert_eq!(names.len(), 1, "{t}");
    let r = json(&e.task("t").join(&names[0]));
    assert_eq!(r["survivors"][0]["pid"], left.id(), "{r}");
    assert!(
        t.contains(
            "denial retry failed: timeout after 5 s (process tree killed; 1 processes survived"
        ),
        "{t}"
    );
    // what the survivor may still write to: the output files of both turns
    assert_eq!(temp_files(&e), 2, "{r}");
    left.kill().unwrap();
    left.wait().unwrap();
    // the next start removes them, and its own at its end
    let next = e
        .cmd(&[&start[..], &["--timeout-sec", "3"]].concat())
        .env("CODEX_CONSULT_AGY_EXE", &agy)
        .output();
    assert_eq!(temp_files(&e), 0, "{}", text(&next.unwrap()));
}

// A cancel that looks in another temporary directory than the run wrote to does not call it done.
#[test]
fn a_cancel_with_another_temporary_directory_keeps_the_record() {
    let e = setup("other-tmp", 1, &[]);
    e.mode("m1", HANGS);
    let (code, t) = e.c3(&["consult", "--task", "t", "--prompt", "x", "--detach"]);
    assert_eq!(code, Some(0), "{t}");
    wait_for("the engine turn", || hangs(&e, "m1"));
    let id = e.status("t")["id8"].as_str().unwrap().to_string();
    let cancel = ["consult", "--task", "t", "--cancel", "--id", &id];
    let o = e.cmd(&cancel).env("TMPDIR", &e.work).output().unwrap();
    let t = text(&o);
    assert_eq!(o.status.code(), Some(1), "{t}");
    let hint = format!("TMPDIR={}", e.work.join("tmp").display());
    assert!(t.contains(&hint), "{t}");
    assert_eq!((pending(&e.task("t")).len(), temp_files(&e)), (1, 1), "{t}");
    let (code, t) = e.c3(&cancel);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!((pending(&e.task("t")).len(), temp_files(&e)), (0, 0), "{t}");
}

// A temporary file that cannot be removed at a good end: a warning names it, the exit stays, and the
// record stays until the next start removes it.
#[test]
fn a_temporary_file_that_stays_is_named_and_recorded() {
    let e = setup("tmp-stays", 1, &[]);
    let tmp = e.work.join("tmp");
    let mode = |m: u32| {
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(m)).unwrap();
    };
    e.mode("m1", "echo >\"$o\"; chmod 555 \"$here/tmp\"");
    let start = ["consult", "--task", "t", "--prompt", "x"];
    let (code, t) = e.c3(&start);
    mode(0o755);
    assert_eq!(code, Some(0), "{t}");
    let said = line(&t, "could not be removed");
    assert!(
        said.contains("WARNING") && said.contains("codex-consult-"),
        "{t}"
    );
    assert_eq!((pending(&e.task("t")).len(), temp_files(&e)), (1, 2), "{t}");
    e.mode("m1", "");
    let (code, t) = e.c3(&start);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!((pending(&e.task("t")).len(), temp_files(&e)), (0, 0), "{t}");
}

// The reply of a continuation that cannot be published: the file it came from is kept and named.
#[test]
fn the_kept_original_is_the_file_the_reply_came_from() {
    let e = setup("original", 1, &[]);
    e.mode(
        "m1",
        r#"case "$*" in *resume*) mkdir "$here/repo/.collab/t/handoffs/01-codex-reply.reply.json";; *) sleep 120;; esac"#,
    );
    let (code, t) = e.c3(&[
        "consult",
        "--task",
        "t",
        "--prompt",
        "x",
        "--timeout-sec",
        "3",
    ]);
    assert_ne!(code, Some(0), "{t}");
    let said = line(&t, "original kept at ");
    let at = said.split("original kept at ").nth(1).unwrap();
    let at = at.split(".md").next().unwrap().to_string() + ".md";
    assert!(at.contains("codex-consult-continue-last-"), "{t}");
    assert_eq!(json(Path::new(&at))["verdict"], "ADVISE", "{t}");
    assert_eq!(temp_files(&e), 1, "{t}");
}

// The ledger has the run and its reservation cannot be removed: said, and the reply's exit stays.
#[test]
fn a_reservation_that_stays_after_the_commit_is_named() {
    let e = setup("receipt", 1, &[]);
    let run = e
        .cmd(&["consult", "--task", "t", "--prompt", "x"])
        .env("CODEX_CONSULT_TEST_COMMIT_PAUSE_MS", "3000")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let task = e.task("t");
    wait_for("the commit", || {
        let files = std::fs::read_dir(task.join("handoffs")).unwrap().flatten();
        files
            .map(|f| f.file_name().to_string_lossy().to_string())
            .any(|n| n.ends_with(".md"))
    });
    let record = task.join(&pending(&task)[0]);
    std::fs::remove_file(&record).unwrap();
    std::fs::create_dir(&record).unwrap();
    let o = run.wait_with_output().unwrap();
    let t = text(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    assert_eq!(e.consults("t").len(), 1, "{t}");
    let said = line(&t, "could not be removed");
    assert!(said.contains(&record.display().to_string()), "{t}");
}

// Before its engine turn a member's record names what it does; `--status` says it.
#[test]
fn the_status_names_the_phase_before_the_turn() {
    let e = setup("phase", 1, &[]);
    e.mode("m1", HANGS);
    let (code, t) = e.c3(&["consult", "--task", "t", "--prompt", "x", "--detach"]);
    assert_eq!(code, Some(0), "{t}");
    wait_for("the engine turn", || hangs(&e, "m1"));
    let status = || e.c3(&["consult", "--task", "t", "--status"]).1;
    assert!(status().contains(" - running ("), "{}", status());
    let record = e.task("t").join(&pending(&e.task("t"))[0]);
    let mut r = json(&record);
    for (state, phase, shown) in [
        ("reserved", "worktree", "preparing: worktree"),
        ("reserved", "", "preparing: provider check"),
        ("launching", "", "preparing: the reviewer is being started"),
    ] {
        r["state"] = state.into();
        r["phase"] = phase.into();
        std::fs::write(&record, r.to_string()).unwrap();
        assert!(status().contains(&format!(" - {shown} (")), "{}", status());
    }
    let id = e.status("t")["id8"].as_str().unwrap().to_string();
    let (code, t) = e.c3(&["consult", "--task", "t", "--cancel", "--id", &id]);
    assert_eq!(code, Some(0), "{t}");
}

/// The fake writes a rollout whose 5-hour window is 95 % used, `$KB` KB long, and says one thing.
const SPENDS: &str = r#"
d="$CODEX_HOME/sessions/$(date +%Y/%m/%d)"; mkdir -p "$d"; r="$d/rollout-x-$id.jsonl"
now="$(date -u +%Y-%m-%dT%H:%M:%S.000Z)"
echo "{\"timestamp\":\"$now\",\"type\":\"session_meta\",\"payload\":{\"id\":\"$id\"}}" >"$r"
head -c 700000 /dev/zero | tr '\0' ' ' >>"$r"; echo >>"$r"
echo "{\"timestamp\":\"$now\",\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":null,\"rate_limits\":{\"limit_id\":\"codex\",\"primary\":{\"used_percent\":95.0,\"window_minutes\":300,\"resets_at\":$(($(date +%s)+7200))},\"secondary\":null}}}" >>"$r"
echo '{"type":"item.completed","item":{"id":"i1","type":"reasoning","text":"thinking"}}'
echo '{"type":"item.completed","item":{"id":"i2","type":"agent_message","text":"one finding"}}'
sleep 3
"#;

// A run that has started is not cut at a share of its window; `--budget` still does it, says whose
// stop it was, and the thread may be resumed although it is long.
#[test]
fn only_a_budget_that_was_given_stops_a_run() {
    let e = setup("budget", 1, &[]);
    e.mode("m1", SPENDS);
    let run = |args: &[&str]| {
        let all = [&["consult", "--task", "t", "--provider", "P1"][..], args].concat();
        let o = e
            .cmd(&all)
            .env("CODEX_CONSULT_TEST_BUDGET_POLL_MS", "200")
            .output()
            .unwrap();
        (o.status.code(), text(&o))
    };
    let (code, t) = run(&["--prompt", "x"]);
    assert_eq!(code, Some(0), "{t}");
    let (code, t) = run(&["--prompt", "x", "--mode", "new", "--budget", "90"]);
    assert_ne!(code, Some(0), "{t}");
    let c = e.consults("t").pop().unwrap();
    let outcome = c["bridge_outcome"].as_str().unwrap();
    assert!(
        outcome.starts_with("failed: stopped at the quota budget: "),
        "{outcome}"
    );
    assert!(
        outcome.contains(
            "C3's own budget of 90 % stopped it (--budget), not the vendor's limit; --budget 0"
        ),
        "{outcome}"
    );
    let partial =
        std::fs::read_to_string(e.task("t").join(c["partial_reply"].as_str().unwrap())).unwrap();
    assert!(
        partial.find("one finding").unwrap() < partial.find("thinking").unwrap(),
        "{partial}"
    );
    let thread = c["thread"].as_str().unwrap().to_string();
    e.mode("m1", "");
    let resume = ["--prompt", "go on", "--mode", "resume", "--thread", &thread];
    let (code, t) = run(&resume);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!(
        t.matches("WARNING: C3 itself stopped the last run of thread")
            .count(),
        1,
        "{t}"
    );
    // that run ended by itself: the size counts again
    let (code, t) = run(&resume);
    assert_eq!(code, Some(1), "{t}");
    assert!(t.contains("CODEX_CONSULT_FORK_MAX_KB"), "{t}");
}

// C3 stopped for longer than the stall limit, as in a sleep of the machine: the turn is not a stall.
#[test]
fn a_sleep_of_the_machine_is_no_stall() {
    let e = setup("sleep", 1, &[]);
    e.mode("m1", "echo $$ >\"$here/hangs-$n.pid\"; sleep 2");
    let child = e
        .cmd(&[
            "consult",
            "--task",
            "t",
            "--prompt",
            "x",
            "--stall-sec",
            "4",
        ])
        .env("CODEX_CONSULT_TEST_SLEEP_GAP_SEC", "3")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for("the engine turn", || hangs(&e, "m1"));
    let pid = child.id().to_string();
    let signal = |s: &str| {
        assert!(Command::new("kill")
            .args([s, &pid])
            .status()
            .unwrap()
            .success())
    };
    // the engine sleeps too
    let engine = std::fs::read_to_string(e.work.join("hangs-m1.pid")).unwrap();
    let both = |s: &str| {
        signal(s);
        let k = Command::new("kill").args([s, engine.trim()]).status();
        assert!(k.unwrap().success());
    };
    both("-STOP");
    std::thread::sleep(std::time::Duration::from_secs(6));
    both("-CONT");
    let o = child.wait_with_output().unwrap();
    let t = text(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    assert!(t.contains("C3 did not run for "), "{t}");
    let c = e.consults("t").pop().unwrap();
    let reply = std::fs::read_to_string(e.task("t").join(c["reply"].as_str().unwrap())).unwrap();
    assert!(reply.contains("the machine slept?"), "{reply}");
}

// The report of a panel that lost its required reviewer says so and calls nothing a death; exit 5 is
// kept for `--status`.
#[test]
fn an_incomplete_panel_is_no_death() {
    let e = setup("incomplete", 2, &[]);
    e.mode("m1", TURNED_AWAY);
    let mut args = panel("t", &["--require", "#1", "--panel-all"]);
    args.push("--detach");
    let (code, t) = e.c3(&args);
    assert_eq!(code, Some(0), "{t}");
    let (code, w) = e.c3(&["consult", "--task", "t", "--wait"]);
    assert_eq!(code, Some(5), "{w}");
    assert!(w.contains("WARNING: panel incomplete"), "{w}");
    assert!(!w.contains("vanished") && !w.contains("death"), "{w}");
    // a failed single run ended too
    let e = setup("failed-one", 1, &[]);
    e.mode("m1", TURNED_AWAY);
    let (code, t) = e.c3(&["consult", "--task", "t", "--prompt", "x", "--detach"]);
    assert_eq!(code, Some(0), "{t}");
    let (code, w) = e.c3(&["consult", "--task", "t", "--wait"]);
    assert_eq!(code, Some(1), "{w}");
    assert!(
        w.contains("ended with a failure") && !w.contains("vanished"),
        "{w}"
    );
}
