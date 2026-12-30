//! `c3 dashboard`: the state document of a fixture machine (its numbers, and that no credential,
//! endpoint or vendor text is in it), the server's refusals over a real socket, and that a run, a commit
//! and `--add` keep the project in the machine-wide list.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// The clock of every `--once` run here.
const NOW: &str = "2026-12-30T12:00:00Z";

struct Machine {
    base: PathBuf,
}

impl Machine {
    fn new(tag: &str) -> Machine {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base =
            std::env::temp_dir().join(format!("c3-dash-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let base = std::fs::canonicalize(&base).unwrap();
        std::fs::create_dir_all(base.join("codex/c3-budget")).unwrap();
        std::fs::create_dir_all(base.join("user")).unwrap();
        let m = Machine { base };
        m.repo("shop");
        m
    }

    fn repo(&self, name: &str) -> PathBuf {
        let repo = self.base.join(name);
        std::fs::create_dir_all(&repo).unwrap();
        for args in [
            &["init", "-q"][..],
            &["config", "user.email", "t@example.com"],
            &["config", "user.name", "Test"],
            &["config", "commit.gpgsign", "false"],
        ] {
            let ok = Command::new("git").arg("-C").arg(&repo).args(args).status();
            assert!(ok.unwrap().success());
        }
        repo
    }

    /// `shop-tree`, a linked worktree of `shop`, by the files git keeps.
    fn worktree(&self) {
        self.write("shop-tree/.git", "gitdir: ../shop/.git/worktrees/shop-tree");
        self.write("shop/.git/worktrees/shop-tree/commondir", "../..\n");
    }

    fn write(&self, path: &str, text: &str) {
        let p = self.base.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_c3"));
        cmd.args(args).current_dir(self.base.join("shop"));
        for (k, _) in std::env::vars_os() {
            let name = k.to_string_lossy().to_string();
            if c3_core::host::is_host_marker(&name)
                || name.starts_with("C3_CHILD")
                || name.starts_with("CODEX_CONSULT_")
            {
                cmd.env_remove(k);
            }
        }
        cmd.env("CODEX_HOME", self.base.join("codex"))
            .env("HOME", self.base.join("user"))
            .env("USERPROFILE", self.base.join("user"))
            .env("CODEX_CONSULT_TEST_MODE", "1")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_CONFIG", "none")
            .env("C3_PRIORS", "off")
            .env("C3_CI_CHECK", "off")
            .env("C3_UPDATE_CHECK", "off")
            .env("C3_MAINTAIN", "off")
            .stdin(Stdio::null());
        cmd
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let out = self.command(args).output().unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    /// `c3 dashboard --once --json` at [`NOW`]: the document and its text.
    fn state(&self) -> (Value, String) {
        let out = self
            .command(&["dashboard", "--once", "--json"])
            .env("CODEX_CONSULT_NOW", NOW)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success(),
            "{text}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        (serde_json::from_str(&text).unwrap(), text)
    }

    /// [`Machine::state`] with the machine's Grok, Vibe and C3 configuration here, and an end to the wait.
    #[cfg(unix)]
    fn state_in_time(&self, what: &str) -> (Value, String) {
        let mut child = self
            .command(&["dashboard", "--once", "--json"])
            .env("GROK_HOME", self.base.join("grok"))
            .env("VIBE_HOME", self.base.join("vibe"))
            .env_remove("MISTRAL_API_KEY")
            .env_remove("C3_CONFIG")
            .env_remove("C3_MAINTAIN")
            .env("CODEX_CONSULT_NOW", NOW)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = child.stdout.take().unwrap();
        let text = std::thread::spawn(move || {
            let mut text = String::new();
            out.read_to_string(&mut text).unwrap();
            text
        });
        let began = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if began.elapsed() > Duration::from_secs(30) {
                let _ = child.kill();
                let _ = child.wait();
                panic!("{what} held the reader");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let text = text.join().unwrap();
        (serde_json::from_str(&text).unwrap(), text)
    }

    fn listed(&self) -> Vec<String> {
        let text = std::fs::read_to_string(self.base.join("codex/c3/projects.json"));
        let v: Value = serde_json::from_str(&text.unwrap_or("{}".into())).unwrap();
        let roots = v["projects"].as_array().cloned().unwrap_or_default();
        roots
            .iter()
            .map(|p| {
                let root = Path::new(p["root"].as_str().unwrap());
                root.file_name().unwrap().to_string_lossy().into_owned()
            })
            .collect()
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

const ROSTER: &str = r#"{
  "roster_version": 1,
  "reviewers": [
    { "provider": "openai", "model": "gpt-6.3-astra" },
    { "provider": "glm-route", "engine": "claude", "model": "glm-5.4", "auth": "endpoint", "plan": "glmplan",
      "endpoint": { "base_url": "https://hidden-endpoint.example/api", "env_key": "HIDDEN_KEY_VARIABLE" } },
    { "provider": "meta", "engine": "muse", "model": "muse-one", "plan": "metaplan" }
  ]
}"#;

fn consult(id: &str, finished: &str, more: Value) -> Value {
    let mut c = json!({
        "n": 1, "when": finished, "finished_at": finished, "purpose": "diff-review", "consult_id": id,
        "reviewer": {
            "provider": "glm-route", "model": "glm-5.4", "engine": "claude",
            "provider_config": { "base_url": "https://hidden-endpoint.example/api", "env_key": "HIDDEN_KEY_VARIABLE" }
        },
        "command": "claude --hidden-command", "bridge_outcome": "usable reply", "structured": true,
        "verdict": "HOLD", "verdict_reason": "hidden reply text", "wall_seconds": 60,
        "usage": { "input_tokens": 1000, "cached_input_tokens": 400, "output_tokens": 50 }
    });
    for (k, v) in more.as_object().unwrap() {
        c[k] = v.clone();
    }
    c
}

fn ledger(consults: &[Value]) -> String {
    json!({ "task_id": "t", "cwd": "", "codex": { "tool": "", "consults": consults } }).to_string()
}

#[test]
fn the_state_of_a_fixture_machine() {
    let m = Machine::new("state");
    m.write("codex/codex-consult-roster.json", ROSTER);
    // half a week gone and 30 % used; a reading of three days ago
    m.write(
        "codex/c3-budget/glmplan.json",
        r#"{"window":"week","used_ratio":0.3,"resets_at":"2027-01-03T00:00:00Z","observed_at":"2026-12-30T12:00:00Z"}"#,
    );
    m.write(
        "codex/c3-budget/metaplan.json",
        r#"{"window":"week","used_ratio":0.3,"resets_at":"2027-01-03T00:00:00Z","observed_at":"2026-12-27T12:00:00Z"}"#,
    );
    let book = ledger(&[
        consult("id-1", "2026-12-30T10:00:00Z", json!({})),
        consult(
            "id-2",
            "2026-12-10T10:00:00Z",
            json!({
                "reviewer": { "provider": "glm-route", "model": "GLM-5.4", "engine": "claude" },
                "usage": null, "verdict": "", "bridge_outcome": "failed: claude exit 1 - hidden vendor words",
                "provider_failure": { "class": "quota", "message": "hidden vendor words" }
            }),
        ),
        consult("id-3", "2026-10-01T10:00:00Z", json!({})),
    ]);
    m.write("shop/.collab/pay/sessions.json", &book);
    m.write("shop/.collab/pay/handoffs/01-x.md", "hidden reply text");
    m.write("shop/.collab/broken/sessions.json", "{ hidden broken text");
    m.write(
        "shop/.collab/build/work/01-glm-route-glm-5.4/run.json",
        &json!({
            "id": "01-glm-route-glm-5.4", "task": "build", "seq": 1, "provider": "glm-route", "model": "glm-5.4",
            "engine": "claude", "argv": ["--hidden-command"], "child_env_scrubbed": [],
            "started": "2026-12-30T11:00:00Z", "ended": "2026-12-30T11:10:00Z", "status": "died",
            "error": "hidden vendor words",
            "usage": { "input_tokens": 10, "cache_read_input_tokens": 5, "output_tokens": 7 }
        })
        .to_string(),
    );
    // a linked worktree carries a copy of the ledger, and one consultation of its own
    m.worktree();
    let own = consult(
        "id-4",
        "2026-12-30T09:00:00Z",
        json!({ "verdict": "ACCEPT" }),
    );
    m.write("shop-tree/.collab/pay/sessions.json", &book);
    m.write("shop-tree/.collab/own/sessions.json", &ledger(&[own]));
    let at = |name: &str| m.base.join(name).to_string_lossy().into_owned();
    m.write(
        "codex/c3/projects.json",
        &json!({ "version": 1, "projects": [
            { "root": at("shop-tree"), "collabs": [at("shop-tree/.collab")], "last_used": NOW },
            { "root": at("shop"), "collabs": [at("shop/.collab")], "last_used": NOW },
            { "root": at("shop-link"), "collabs": [at("shop/.collab")], "last_used": NOW },
            { "root": at("gone"), "collabs": [], "last_used": NOW },
        ] })
        .to_string(),
    );
    // the same folder by a second name
    #[cfg(unix)]
    std::os::unix::fs::symlink(m.base.join("shop"), m.base.join("shop-link")).unwrap();
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J", &at("shop-link"), &at("shop")])
        .output()
        .unwrap()
        .status
        .success());

    let (s, text) = m.state();

    let names: Vec<&str> = (s["projects"].as_array().unwrap().iter())
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["shop", "shop-tree"]);
    assert_eq!(s["projects_missing"], 1);
    assert_eq!(s["problems"].as_array().unwrap().len(), 1, "{text}");
    assert_eq!(s["problems"][0]["what"], "file");
    assert!(s["problems"][0]["path"]
        .as_str()
        .unwrap()
        .contains("broken"));

    // the consultation both checkouts carry counts once, for the main one
    let recent = s["flow"]["recent"].as_array().unwrap();
    let line = |r: &Value| {
        let f = |k: &str| r[k].as_str().unwrap().to_string();
        format!(
            "{} {} {} {} {}",
            f("project"),
            f("task"),
            f("kind"),
            f("verdict"),
            f("outcome")
        )
    };
    assert_eq!(
        recent.iter().map(line).collect::<Vec<_>>(),
        [
            "shop build work  died",
            "shop pay consult HOLD usable",
            "shop-tree own consult ACCEPT usable",
            "shop pay consult  quota",
            "shop pay consult HOLD usable",
        ]
    );

    let models = s["models"].as_array().unwrap();
    assert_eq!(models.len(), 3);
    let glm = models.iter().find(|r| r["model"] == "glm-5.4").unwrap();
    assert_eq!(glm["last_use"], "2026-12-30T11:10:00Z");
    let use_of = |r: &Value| {
        [
            "consults",
            "worker_runs",
            "failures",
            "tokens_in",
            "tokens_cached",
            "tokens_out",
            "tokens_unknown",
        ]
        .map(|k| r[k].as_i64().unwrap())
    };
    assert_eq!(use_of(&glm["d7"]), [2, 1, 1, 1210, 805, 107, 0]);
    assert_eq!(use_of(&glm["d30"]), [3, 1, 2, 1210, 805, 107, 1]);
    assert_eq!(glm["d7"]["wall_seconds"], 720.0);

    let window = |plan: &str| {
        let plans = s["plans"].as_array().unwrap();
        plans.iter().find(|p| p["name"] == plan).unwrap()["windows"][0].clone()
    };
    assert_eq!(window("glmplan")["state"], "left");
    assert!((window("glmplan")["left"].as_f64().unwrap() - 0.4).abs() < 1e-6);
    assert_eq!(window("metaplan")["state"], "stale");
    assert_eq!(window("metaplan")["left"], Value::Null);

    // no credential, not even its variable's name, no endpoint, no reply, no vendor text, no command
    for secret in [
        "hidden", "HIDDEN", "env_key", "base_url", "endpoint", "https://",
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

#[test]
fn a_roster_that_cannot_be_used_is_said_and_the_rest_is_shown() {
    let m = Machine::new("noroster");
    m.write("codex/codex-consult-roster.json", "{ hidden");
    let book = ledger(&[consult("id-1", "2026-12-30T10:00:00Z", json!({}))]);
    m.write("shop/.collab/pay/sessions.json", &book);
    let (s, text) = m.state();
    assert_eq!(s["problems"][0]["what"], "roster", "{text}");
    assert_eq!(s["flow"]["recent"].as_array().unwrap().len(), 1);
    assert_eq!(s["models"][0]["position"], Value::Null);
    assert_eq!(s["health"]["out"], Value::Null, "nobody knows who is out");
    assert!(!text.contains("hidden"), "{text}");
}

#[test]
fn records_that_cannot_be_read_are_unknown_not_fine() {
    let m = Machine::new("unknown");
    m.write("codex/codex-consult-roster.json", ROSTER);
    let (s, text) = m.state();
    assert_eq!(s["health"]["out"], json!([]), "{text}");
    assert_eq!(s["health"]["maintain_known"], true);
    m.write("codex/codex-consult-health.json", "{ hidden");
    m.write("codex/c3/maintain/state.json", "{ hidden");
    let (s, text) = m.state();
    assert_eq!(s["health"]["out"], Value::Null, "{text}");
    assert_eq!(s["health"]["maintain_known"], false);
    let what: Vec<&str> = (s["problems"].as_array().unwrap().iter())
        .map(|p| p["what"].as_str().unwrap())
        .collect();
    assert_eq!(what, ["health", "maintain"]);
    assert!(!text.contains("hidden"), "{text}");
}

#[test]
fn a_repository_with_its_ledger_in_the_project_folder_is_shown() {
    let m = Machine::new("inside");
    let book = ledger(&[consult("id-1", "2026-12-30T10:00:00Z", json!({}))]);
    m.write("shop/.c3/collab/pay/sessions.json", &book);
    let (s, text) = m.state();
    assert_eq!(s["projects"][0]["name"], "shop", "{text}");
    assert_eq!(s["flow"]["recent"][0]["task"], "pay");
    // both places count, and a consultation in both counts once
    let more = consult("id-2", "2026-12-30T11:00:00Z", json!({}));
    let first = consult("id-1", "2026-12-30T10:00:00Z", json!({}));
    m.write("shop/.collab/old/sessions.json", &ledger(&[first, more]));
    let (s, text) = m.state();
    assert_eq!(s["flow"]["recent"].as_array().unwrap().len(), 2, "{text}");
}

#[test]
fn a_run_that_several_worktrees_carry_is_shown_once() {
    let m = Machine::new("copies");
    m.worktree();
    let me = std::process::id();
    let status = |id: &str, state: &str, pid: u32| {
        json!({
            "status_version": 1, "id": id, "id8": id, "task": "pay", "kind": "run", "state": state,
            "started": "2026-12-30T11:59:00Z", "pid": pid, "purpose": "decision", "members": []
        })
        .to_string()
    };
    let work = |state: &str, pid: u32| {
        json!({
            "id": "01-a-b", "task": "pay", "seq": 1, "provider": "a", "model": "b", "engine": "claude",
            "argv": [], "child_env_scrubbed": [], "started": "2026-12-30T11:00:00Z",
            "ended": if state == "done" { json!("2026-12-30T11:30:00Z") } else { Value::Null },
            "status": state, "pid": pid
        })
        .to_string()
    };
    let gone = 4_000_000_000;
    for repo in ["shop", "shop-tree"] {
        let at = |f: &str| format!("{repo}/.collab/pay/{f}");
        m.write(
            &at(".consult.detached-aaaaaaaa.status.json"),
            &status("aaaaaaaa", "running", me),
        );
        // the main checkout has an old copy of a run that ended in the worktree
        let (state, pid) = if repo == "shop" {
            ("running", gone)
        } else {
            ("done", gone)
        };
        m.write(
            &at(".consult.detached-bbbbbbbb.status.json"),
            &status("bbbbbbbb", state, pid),
        );
        m.write(&at("work/01-a-b/run.json"), &work(state, pid));
    }
    let at = |name: &str| m.base.join(name).to_string_lossy().into_owned();
    m.write(
        "codex/c3/projects.json",
        &json!({ "version": 1, "projects": [
            { "root": at("shop-tree"), "collabs": [], "last_used": NOW },
            { "root": at("shop"), "collabs": [], "last_used": NOW },
        ] })
        .to_string(),
    );
    let (s, text) = m.state();
    let running = s["flow"]["running"].as_array().unwrap();
    assert_eq!(running.len(), 1, "{text}");
    assert_eq!(running[0]["project"], "shop");
    let recent = s["flow"]["recent"].as_array().unwrap();
    assert_eq!(recent.len(), 1, "{text}");
    assert_eq!(
        (&recent[0]["kind"], &recent[0]["outcome"]),
        (&json!("work"), &json!("done"))
    );
}

/// The same task, run number and second in another repository is another run.
#[test]
fn runs_of_unrelated_repositories_stay_apart() {
    let m = Machine::new("apart");
    m.worktree();
    m.repo("other");
    let work = |state: &str, pid: u32| {
        json!({
            "id": "01-a-b", "task": "pay", "seq": 1, "provider": "a", "model": "b", "engine": "claude",
            "argv": [], "child_env_scrubbed": [], "started": "2026-12-30T11:00:00Z",
            "ended": if state == "done" { json!("2026-12-30T11:30:00Z") } else { Value::Null },
            "status": state, "pid": pid
        })
        .to_string()
    };
    let run = ".collab/pay/work/01-a-b/run.json";
    m.write(&format!("shop/{run}"), &work("done", 1));
    m.write(&format!("shop-tree/{run}"), &work("done", 1));
    m.write(
        &format!("other/{run}"),
        &work("running", std::process::id()),
    );
    let project = |name: &str| {
        let root = m.base.join(name).to_string_lossy().into_owned();
        json!({ "root": root, "collabs": [], "last_used": NOW })
    };
    let projects = ["shop-tree", "shop", "other"].map(project);
    m.write(
        "codex/c3/projects.json",
        &json!({ "version": 1, "projects": projects }).to_string(),
    );
    let (s, text) = m.state();
    let projects = |list: &str| -> Vec<String> {
        let rows = s["flow"][list].as_array().unwrap().iter();
        rows.map(|r| r["project"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(projects("running"), ["other"], "{text}");
    assert_eq!(projects("recent"), ["shop"], "{text}");
}

/// Pipes in place of the machine-wide health file and Grok's log hold nothing up either.
/// Every file the state is made of, as a pipe nobody writes to and as a file over the limit: nothing
/// waits, the file is named, and what depends on it is unknown.
#[cfg(unix)]
#[test]
fn no_input_of_the_state_holds_the_reader() {
    let m = Machine::new("homepipe");
    m.write(
        "codex/codex-consult-roster.json",
        r#"{ "roster_version": 1, "reviewers": [
            { "provider": "openai", "model": "gpt-6.3-astra" },
            { "provider": "grok", "engine": "grok", "model": "grok-4.7", "plan": "supergrok" },
            { "provider": "zai", "engine": "zcode", "model": "glm-5.4", "plan": "glmplan" },
            { "provider": "anthropic", "engine": "claude", "model": "fable", "auth": "subscription" },
            { "provider": "mistral", "engine": "vibe", "model": "mistral-large-4" }
        ] }"#,
    );
    let book = ledger(&[consult("id-1", "2026-12-30T10:00:00Z", json!({}))]);
    m.write("shop/.collab/pay/sessions.json", &book);
    let day = chrono::Local::now()
        .format("codex/sessions/%Y/%m/%d")
        .to_string();
    let rollout = format!("{day}/rollout-2026-12-30T10-00-00-x.jsonl");
    // the file, and what of the health is unknown without it
    for (input, unknown) in [
        ("codex/codex-consult-health.json", "out"),
        ("codex/codex-consult-roster.json", "out"),
        ("codex/config.toml", "out"),
        ("codex/c3/config.json", ""),
        ("codex/c3/projects.json", ""),
        ("codex/c3/maintain/state.json", "maintain"),
        ("codex/c3-budget/.cache-grok-supergrok.json", "out"),
        ("codex/c3-budget/.cache-zai-glmplan.json", "out"),
        ("codex/c3-budget/.cache-claude-login-fable.json", "out"),
        ("codex/c3-budget/glmplan.json", "out"),
        (rollout.as_str(), "out"),
        ("grok/logs/unified.jsonl", "out"),
        ("vibe/auth_mechanism.json", "out"),
    ] {
        let path = m.base.join(input);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let before = std::fs::read(&path).ok();
        for huge in [false, true] {
            // these two are read from their end, whatever their size
            if huge && (input.contains("rollout") || input.contains("unified")) {
                continue;
            }
            let _ = std::fs::remove_file(&path);
            if huge {
                let f = std::fs::File::create(&path).unwrap();
                f.set_len(64 * 1024 * 1024 + 1).unwrap();
            } else {
                assert!(Command::new("mkfifo")
                    .arg(&path)
                    .status()
                    .unwrap()
                    .success());
            }
            let (s, text) = m.state_in_time(input);
            assert_eq!(s["flow"]["recent"][0]["task"], "pay", "{text}");
            let named = s["problems"].as_array().unwrap().iter();
            let named = named.filter(|p| p["path"].as_str().unwrap().ends_with(input));
            assert_eq!(named.count(), 1, "{input} ({huge}): {text}");
            let out = s["health"]["out"].is_null();
            assert_eq!(out, unknown == "out", "{input} ({huge}): {text}");
            let known = s["health"]["maintain_known"] == true;
            assert_eq!(known, unknown != "maintain", "{input} ({huge}): {text}");
            std::fs::remove_file(&path).unwrap();
        }
        if let Some(b) = before {
            std::fs::write(&path, b).unwrap();
        }
    }
    let (s, text) = m.state_in_time("none");
    assert_eq!(s["problems"], json!([]), "{text}");
    assert!(s["health"]["out"].is_array(), "{text}");
}

/// A pipe nobody writes to, and a file over the limit, are named and hold nothing up.
#[cfg(unix)]
#[test]
fn a_file_that_would_hold_the_reader_is_not_read() {
    let m = Machine::new("pipe");
    let book = ledger(&[consult("id-1", "2026-12-30T10:00:00Z", json!({}))]);
    m.write("shop/.collab/pay/sessions.json", &book);
    std::fs::create_dir_all(m.base.join("shop/.collab/pipe/work/01-a-b")).unwrap();
    for pipe in [
        "sessions.json",
        ".consult.detached-aaaaaaaa.status.json",
        "work/01-a-b/run.json",
    ] {
        let path = m.base.join("shop/.collab/pipe").join(pipe);
        assert!(Command::new("mkfifo").arg(path).status().unwrap().success());
    }
    m.write("shop/.collab/huge/sessions.json", "");
    let huge = std::fs::File::options()
        .write(true)
        .open(m.base.join("shop/.collab/huge/sessions.json"))
        .unwrap();
    huge.set_len(64 * 1024 * 1024 + 1).unwrap();

    let server = Server::start(&m);
    let began = Instant::now();
    let s = server.state();
    assert!(began.elapsed() < Duration::from_secs(10));
    assert_eq!(s["flow"]["recent"][0]["task"], "pay");
    let problems = s["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 4, "{problems:?}");
    assert!(
        problems.iter().all(|p| p["what"] == "skipped"),
        "{problems:?}"
    );
}

#[test]
fn a_run_a_commit_and_a_hand_keep_the_project_in_the_list() {
    let m = Machine::new("list");
    // a dry run starts nothing and keeps nothing
    let dry = ["consult", "--task", "t", "--dry-run", "--prompt", "x"];
    m.run(&dry);
    assert!(m.listed().is_empty());

    // a codex that signs in and answers nothing: the run fails, but it did run here
    let fake = m.base.join(if cfg!(windows) {
        "fake-codex.cmd"
    } else {
        "fake-codex"
    });
    std::fs::write(
        &fake,
        if cfg!(windows) {
            "@echo Logged in using ChatGPT\r\n"
        } else {
            "#!/bin/sh\necho Logged in using ChatGPT\n"
        },
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let out = m
        .command(&[
            "consult",
            "--task",
            "t",
            "--prompt",
            "x",
            "--model",
            "gpt-6.2-sol",
            "--provider",
            "openai",
        ])
        .env("CODEX_CONSULT_EXE", &fake)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(
        m.listed(),
        ["shop"],
        "{said}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let other = m.repo("other");
    std::fs::write(other.join("a.txt"), "a\n").unwrap();
    let out = m
        .command(&["finish", "--message", "m", "--status", "s"])
        .current_dir(&other)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(m.listed(), ["other", "shop"]);

    m.repo("third");
    let (code, out, err) = m.run(&["dashboard", "--add", "../third"]);
    assert_eq!(code, 0, "{out}\n{err}");
    assert_eq!(m.listed(), ["third", "other", "shop"]);
    let (code, _, err) = m.run(&["dashboard", "--add", "../nowhere"]);
    assert_eq!((code, m.listed().len()), (1, 3), "{err}");
}

// --------------------------------------------------------------------------- the server

/// The process, its port and the key of its address.
struct Server(Child, u16, String);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Server {
    fn start(m: &Machine) -> Server {
        let mut child = m
            .command(&["dashboard", "--port", "0"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let address = line.trim().split("127.0.0.1:").nth(1).unwrap_or("");
        let (port, key) = address.split_once("/?k=").unwrap_or(("", ""));
        let server = Server(child, port.parse().unwrap_or(0), key.to_string());
        assert!(server.1 > 0 && server.2.len() >= 32, "{line}");
        server
    }

    fn connect(&self) -> TcpStream {
        let s = TcpStream::connect(("127.0.0.1", self.1)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        s
    }

    /// A request that shows the key as the page does.
    fn ask(&self, first: &str, host: &str) -> String {
        self.send(&format!(
            "{first} HTTP/1.1\r\nHost: {host}\r\nX-C3-Key: {}\r\n\r\n",
            self.2
        ))
    }

    #[cfg(unix)]
    fn state(&self) -> Value {
        let answer = self.ask("GET /api/state", &format!("127.0.0.1:{}", self.1));
        serde_json::from_str(answer.split("\r\n\r\n").nth(1).unwrap()).expect(&answer)
    }

    fn send(&self, request: &str) -> String {
        let mut s = self.connect();
        s.write_all(request.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }
}

#[test]
fn the_server_answers_this_machine_and_refuses_the_rest() {
    let m = Machine::new("server");
    let book = ledger(&[consult("id-1", "2026-12-30T10:00:00Z", json!({}))]);
    m.write("shop/.collab/pay/sessions.json", &book);
    let server = Server::start(&m);
    let host = format!("127.0.0.1:{}", server.1);

    // clients that open a connection and say nothing, or too little, hold nobody up
    let silent = server.connect();
    let mut half = server.connect();
    half.write_all(b"GET / HTTP/1.1\r\nHost:").unwrap();
    let began = Instant::now();

    let page = server.ask(&format!("GET /?k={}", server.2), &host);
    assert!(page.starts_with("HTTP/1.1 200 OK\r\n"), "{page}");
    let head = page.split("\r\n\r\n").next().unwrap().to_ascii_lowercase();
    assert!(head.contains("content-security-policy: default-src 'none'; script-src 'nonce-"));
    assert!(head.contains("x-content-type-options: nosniff"));
    assert!(!head.contains("access-control-"), "{head}");
    assert!(!page.contains("{{nonce}}"));
    assert!(!page.contains(&server.2), "the key is in the page");

    let state = server.ask("GET /api/state", &format!("localhost:{}", server.1));
    let body = state.split("\r\n\r\n").nth(1).unwrap();
    let state: Value = serde_json::from_str(body).unwrap();
    assert_eq!(state["flow"]["recent"][0]["task"], "pay");
    assert!(
        began.elapsed() < Duration::from_secs(4),
        "{:?}",
        began.elapsed()
    );

    // without the key: another account of this machine
    for request in ["GET /?k=0 ", "GET /api/state "] {
        let answer = server.send(&format!("{request}HTTP/1.1\r\nHost: {host}\r\n\r\n"));
        assert!(answer.starts_with("HTTP/1.1 403 "), "{request}: {answer}");
        assert!(!answer.contains("pay") && !answer.contains(&server.2));
    }

    // the page alone, as after a reload: no data and no key in it
    let bare = server.send(&format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n"));
    assert!(bare.starts_with("HTTP/1.1 200 ") && !bare.contains(&server.2));
    assert!(!bare.contains("\"pay\""));

    let code = |first: &str, host: &str| server.ask(first, host)[9..12].to_string();
    assert_eq!(code("GET /api/state", "rebound.example"), "403");
    assert_eq!(
        code("GET /api/state", &format!("rebound.example:{}", server.1)),
        "403"
    );
    assert_eq!(code("POST /api/state", &host), "405");
    assert_eq!(code("GET /../../etc/passwd", &host), "404");

    let mut long = server.connect();
    let _ = write!(long, "GET / HTTP/1.1\r\nX: {}", "a".repeat(9000));
    let mut out = String::new();
    let _ = long.read_to_string(&mut out);
    assert!(out.starts_with("HTTP/1.1 431 "), "{out}");
    drop((silent, half));

    // a port that was asked for is taken or refused
    let port = server.1.to_string();
    let (exit, _, err) = m.run(&["dashboard", "--port", &port]);
    assert_eq!(exit, 1, "{err}");
    assert!(err.contains("cannot be used"), "{err}");
}
