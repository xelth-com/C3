//! `c3 roster` end to end through the real `c3` binary: the view, the switch, what a switched-off
//! native route does to its fallback, and the session-start line. Every run has a scratch codex home,
//! a scratch user home and a roster of its own; no real roster is read or written.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// #1 the native route (plan `nat`), #2 its fallback, #3 an entry of its own. All three are codex
/// providers on the loopback address that need no credential.
fn roster(native_ext: &str) -> String {
    format!(
        r##"{{
  "roster_version": 1,
  "reviewers": [
    {{"provider": "nat-route",   "model": "gpt-6", "plan": "nat", "lab": "lab-a", "auth": "none"{native_ext}}},
    {{"provider": "spare", "model": "gpt-6", "lab": "lab-b", "auth": "none", "ext": {{"c3": {{"stands_in_for": "nat-route"}}}}}},
    {{"provider": "third", "model": "gpt-6", "lab": "lab-c", "plan": "third-plan", "auth": "none"}}
  ]
}}
"##
    )
}

struct Fixture {
    base: PathBuf,
    repo: PathBuf,
    home: PathBuf,
    user: PathBuf,
    roster: PathBuf,
    fake: PathBuf,
    port: u16,
}

impl Fixture {
    fn new(tag: &str, roster_text: &str, port: u16) -> Fixture {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base =
            std::env::temp_dir().join(format!("c3-roster-{tag}-{}-{nanos}", std::process::id()));
        let (repo, home, user) = (base.join("repo"), base.join("home"), base.join("user"));
        for d in [&repo, &home, &user] {
            std::fs::create_dir_all(d).unwrap();
        }
        let git = |args: &[&str]| {
            let ok = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(args)
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q"]);
        git(&["config", "user.email", "t@example.com"]);
        git(&["config", "user.name", "Test"]);
        std::fs::write(repo.join("a.txt"), "a\n").unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-qm", "init"]);
        let mut toml = String::from("model = \"gpt-6\"\n");
        for p in ["nat-route", "spare", "third"] {
            toml.push_str(&format!(
                "\n[model_providers.{p}]\nbase_url = \"http://127.0.0.1:{port}/{p}/v1\"\nwire_api = \"responses\"\n"
            ));
        }
        std::fs::write(home.join("config.toml"), toml).unwrap();
        let roster = home.join("codex-consult-roster.json");
        std::fs::write(&roster, roster_text).unwrap();
        // every engine's launcher: it writes down that it was started
        let fake = base.join(if cfg!(windows) { "fake.cmd" } else { "fake.sh" });
        let script = if cfg!(windows) {
            "@echo off\r\necho %* >> \"%~dp0started.log\"\r\necho codex-cli 0.155.1-fake\r\n"
                .to_string()
        } else {
            format!(
                "#!/bin/sh\necho \"$@\" >> '{}'\necho 'codex-cli 0.155.1-fake'\n",
                base.join("started.log").display()
            )
        };
        std::fs::write(&fake, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Fixture {
            base,
            repo,
            home,
            user,
            roster,
            fake,
            port,
        }
    }

    /// `c3 <args>` with nothing of this machine's environment but the path.
    fn cmd(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_c3"));
        cmd.env_clear();
        for k in ["PATH", "SystemRoot", "TEMP", "TMP", "PATHEXT", "ComSpec"] {
            if let Some(v) = std::env::var_os(k) {
                cmd.env(k, v);
            }
        }
        let proxy = format!("http://127.0.0.1:{}", self.port);
        for k in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
            cmd.env(k, &proxy).env(k.to_lowercase(), &proxy);
        }
        cmd.current_dir(&self.repo)
            .args(args)
            .env("CODEX_HOME", &self.home)
            .env("HOME", &self.user)
            .env("USERPROFILE", &self.user)
            .env("CLAUDE_CONFIG_DIR", self.base.join("no-claude"))
            .env("CODEX_CONSULT_EXE", &self.fake)
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_CONFIG", "none")
            .env("C3_PRIORS", "off")
            .env("C3_CI_CHECK", "off")
            .env("C3_BRANCH_CHECK", "off")
            .env("C3_UPDATE_CHECK", "off")
            .env("C3_REPO_MODELS", "off")
            .env("C3_MAINTAIN", "off")
            .stdin(Stdio::null());
        cmd
    }

    /// Runs it: (exit code, stdout, stderr).
    fn c3(&self, args: &[&str]) -> (i32, String, String) {
        texts(self.cmd(args).output().unwrap())
    }

    fn ok(&self, args: &[&str]) -> String {
        let (code, out, err) = self.c3(args);
        assert_eq!(code, 0, "{args:?}\n{out}{err}");
        out
    }

    fn text(&self) -> String {
        std::fs::read_to_string(&self.roster).unwrap()
    }

    /// `ext.c3` of the roster file, by the rules of 0.2.28: `inactive` holds non-empty strings only.
    fn c3_ext(&self) -> serde_json::Value {
        let v: serde_json::Value = serde_json::from_str(&self.text()).unwrap();
        let ext = v["ext"]["c3"].clone();
        assert!(ext["inactive"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i.as_str().is_some_and(|s| !s.trim().is_empty())));
        ext
    }

    /// The reviewer the bare walk would seat on an acceptance (no acceptor marked: the walk).
    fn walk(&self) -> String {
        let out = self.ok(&[
            "consult",
            "--task",
            "t",
            "--prompt",
            "x",
            "--purpose",
            "acceptance",
            "--native-effort",
            "high",
            "--dry-run",
        ]);
        out.lines()
            .find(|l| l.starts_with("reviewer "))
            .unwrap_or_else(|| panic!("{out}"))
            .to_string()
    }

    /// The rows of a panel dry run, by position.
    fn panel_row(&self, n: usize) -> Option<String> {
        let out = self.ok(&[
            "consult",
            "--task",
            "t",
            "--prompt",
            "x",
            "--purpose",
            "checkpoint",
            "--panel",
            "--panel-size",
            "2",
            "--panel-seed",
            "s",
            "--native-effort",
            "high",
            "--dry-run",
        ]);
        let head = format!("  #{n} ");
        out.lines().find(|l| l.starts_with(&head)).map(String::from)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn texts(o: Output) -> (i32, String, String) {
    let t = |b: &[u8]| String::from_utf8_lossy(b).replace("\r\n", "\n");
    (o.status.code().unwrap_or(-1), t(&o.stdout), t(&o.stderr))
}

const HELD: &str = "stand-in for #1; it runs when #1 is out";

#[test]
fn a_native_route_switched_off_is_replaced_by_its_fallback() {
    let f = Fixture::new("standin", &roster(""), 9);
    let before = f.text();
    assert!(f.walk().contains("nat-route :: gpt-6"), "{}", f.walk());
    assert!(f.panel_row(2).unwrap().contains(HELD));

    let said = f.ok(&["roster", "off", "nat", "--why", "not renewed"]);
    assert_eq!(said, "plan nat is off now (#1); 2 of 3 entries are on\n");
    assert!(f.walk().contains("spare :: gpt-6"), "{}", f.walk());
    assert_eq!(f.panel_row(1), None);
    let row = f.panel_row(2).unwrap();
    assert!(
        row.contains(" - member, ")
            && row.contains("stands in for #1 (switched off in the roster)"),
        "{row}"
    );
    // the positions stay, and so does every byte of the entries
    let entries = |t: &str| t[..t.find("\n  ]").unwrap()].to_string();
    assert_eq!(entries(&f.text()), entries(&before));
    let ext = f.c3_ext();
    assert_eq!(ext["inactive"], serde_json::json!(["nat"]));
    assert_eq!(ext["inactive_meta"]["nat"]["plan"]["why"], "not renewed");
    // the version before the edit is kept
    let backups = std::fs::read_dir(&f.home)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains(".bak-roster-"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(backups, std::slice::from_ref(&before));

    let said = f.ok(&["roster", "on", "--plan", "nat"]);
    assert_eq!(said, "plan nat is on now (#1); 3 of 3 entries are on\n");
    assert!(f.walk().contains("nat-route :: gpt-6"));
    assert_eq!(f.text(), before, "off then on gives the same bytes");
}

#[test]
fn a_native_route_held_by_its_reserve_or_on_request_does_not_release_its_fallback() {
    let reserve = r#", "ext": {"reserve_percent": 15}"#;
    let f = Fixture::new("reserve", &roster(reserve), 9);
    let resets = (chrono::Utc::now() + chrono::Duration::days(3))
        .format("%Y-%m-%dT%H:%MZ")
        .to_string();
    f.ok(&[
        "budget", "set", "nat", "--window", "week", "--used", "99%", "--resets", &resets,
    ]);
    let native = f.panel_row(1).unwrap();
    assert!(native.contains("reserve"), "{native}");
    assert!(f.panel_row(2).unwrap().contains(HELD));
    let out = f.ok(&[
        "consult",
        "--task",
        "t",
        "--prompt",
        "x",
        "--purpose",
        "framing",
        "--native-effort",
        "high",
        "--dry-run",
    ]);
    assert!(out.contains(HELD), "{out}");
    f.ok(&["roster", "off", "--plan", "nat", "--why", "w"]);
    assert!(f.panel_row(2).unwrap().contains(" - member, "));

    let f = Fixture::new("request", &roster(r#", "ext": {"on_request": true}"#), 9);
    assert!(f.panel_row(2).unwrap().contains(HELD));
    assert!(f.walk().contains("third :: gpt-6"), "{}", f.walk());
    f.ok(&["roster", "off", "nat", "--why", "w"]);
    assert!(f.walk().contains("spare :: gpt-6"), "{}", f.walk());
}

/// Two commands on one roster at the same time, again and again: whoever says it wrote did write, and
/// what the other one refused is not there. Nothing is lost between them.
#[test]
fn two_switches_at_once_lose_nothing() {
    let f = Fixture::new("race", &roster(""), 9);
    for round in 0..8 {
        std::fs::write(&f.roster, roster("")).unwrap();
        let start = |item: &str| {
            f.cmd(&["roster", "off", item, "--why", "w"])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        };
        let runs = [("nat", start("nat")), ("third", start("third"))];
        let mut wrote = 0;
        let results: Vec<(&str, (i32, String, String))> = runs
            .into_iter()
            .map(|(i, c)| (i, texts(c.wait_with_output().unwrap())))
            .collect();
        let list = f.c3_ext()["inactive"].to_string();
        for (item, (code, out, err)) in &results {
            assert!(!out.contains("ATTENTION"), "{out}");
            assert_eq!(
                *code == 0,
                list.contains(&format!("\"{item}\"")),
                "round {round}, {item}: {out}{err} {list}"
            );
            if *code == 0 {
                wrote += 1;
            } else {
                assert!(err.contains("roster changed during the pass"), "{err}");
            }
        }
        assert!(wrote >= 1, "{results:?}");
    }
}

#[test]
fn a_roster_with_plain_strings_works_and_what_is_wrong_is_refused_unwritten() {
    let old = roster("").replace(
        "\n  ]\n}",
        "\n  ],\n  \"ext\": {\"c3\": {\"inactive\": [\"nat\"]}}\n}",
    );
    let f = Fixture::new("old", &old, 9);
    let view = f.ok(&["roster"]);
    assert!(view.contains("3 entries of 3 labs, 2 on, 1 off"), "{view}");
    assert!(view.contains("\noff: plan nat (1) - "), "{view}");
    for args in [
        &["roster", "off", "nobody", "--why", "w"][..],
        &["roster", "off", "third", "--why", " "],
        &["roster", "off", "third", "--why", "two\nlines"],
        &["roster", "on", "third"],
        &["roster", "nolab"],
    ] {
        let (code, _, err) = f.c3(args);
        assert_eq!(code, 1, "{args:?}");
        assert!(err.starts_with("c3 roster: "), "{err}");
    }
    assert_eq!(
        f.c3(&["roster", "off", "third"]).0,
        2,
        "a reason is required"
    );
    assert_eq!(f.text(), old);
    f.ok(&["roster", "on", "nat"]);
    assert_eq!(f.text(), old.replace("[\"nat\"]", "[]"));
}

/// The view reads files only: no launcher is started and nothing connects, to a provider or through a
/// proxy. What it cannot read it calls unknown.
#[test]
fn the_view_starts_nothing_asks_nobody_and_says_what_it_cannot_read() {
    let net = TcpListener::bind("127.0.0.1:0").unwrap();
    net.set_nonblocking(true).unwrap();
    let f = Fixture::new("quiet", &roster(""), net.local_addr().unwrap().port());
    // Vibe is signed in and has no entry
    std::fs::create_dir_all(f.user.join(".vibe")).unwrap();
    std::fs::write(
        f.user.join(".vibe").join("auth_mechanism.json"),
        r#"{"mechanism":"oauth"}"#,
    )
    .unwrap();
    let state = f.home.join("c3").join("maintain");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("state.json"), "not json").unwrap();
    std::fs::write(f.home.join("codex-consult-health.json"), "not json").unwrap();
    let before = files(&f.home);
    for args in [&["roster"][..], &["roster", "lab-a"], &["roster", "--json"]] {
        let mut cmd = f.cmd(args);
        for engine in c3_core::lineage::ENGINE_NAMES {
            if let Some(spec) = c3_core::lineage::engine_spec(engine) {
                cmd.env(spec.exe_env, &f.fake);
            }
        }
        let (code, out, err) = texts(cmd.output().unwrap());
        assert_eq!(code, 0, "{out}{err}");
        if args.len() == 1 {
            assert!(
                out.contains("\nsigned in, without an entry: vibe\n"),
                "{out}"
            );
            assert!(
                out.contains("sign-in unknown: agy, muse, claude, mimo, qwen\n"),
                "{out}"
            );
            let unknown = out.lines().find(|l| l.starts_with("unknown: ")).unwrap();
            assert!(
                unknown.contains("the plans' models (")
                    && unknown.contains("the recorded failures ("),
                "{unknown}"
            );
        }
    }
    assert!(
        !f.base.join("started.log").exists(),
        "a launcher was started"
    );
    assert_eq!(
        net.accept().map(|_| ()).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock,
        "something connected"
    );
    assert_eq!(files(&f.home), before, "the view writes nothing");
}

/// Off is off for every launcher: the thread of a reviewer that is off is not continued, and a
/// provider of the Codex config without an entry is not used when it reaches the endpoint of a plan
/// that is off - neither by name nor as the smoke of `c3 maintain`.
#[test]
fn what_is_off_is_off_for_a_thread_a_config_provider_and_the_smoke() {
    let text = r#"{"roster_version":1,"reviewers":[
        {"provider":"zai","model":"glm-5.4","plan":"glm-plan"},
        {"provider":"third","model":"gpt-6","auth":"none","plan":"third-plan"}
    ]}"#;
    let f = Fixture::new("everywhere", text, 9);
    let config = f.home.join("config.toml");
    let mut toml = std::fs::read_to_string(&config).unwrap();
    for p in ["zai", "zai-codex"] {
        toml.push_str(&format!(
            "\n[model_providers.{p}]\nbase_url = \"https://api.z.ai/api/coding/paas/v4\"\nwire_api = \"responses\"\nenv_key = \"C3_NO_SUCH_KEY\"\n"
        ));
    }
    std::fs::write(&config, toml).unwrap();
    let task = f.repo.join(".collab").join("t");
    std::fs::create_dir_all(&task).unwrap();
    let thread = "0199f3a4-0000-7000-8000-000000000001";
    std::fs::write(
        task.join("sessions.json"),
        serde_json::json!({
            "task_id": "t", "cwd": "",
            "codex": {"tool": "codex-consult", "consults": [{
                "n": 1, "thread": thread, "when": "2026-12-20T10:00:00+01:00",
                "bridge_outcome": "usable reply",
                "reviewer": {"provider": "zai", "model": "glm-5.4", "engine": "codex"}
            }]}
        })
        .to_string(),
    )
    .unwrap();
    let consult = |more: &[&str]| {
        let mut args = vec![
            "consult",
            "--task",
            "t",
            "--prompt",
            "x",
            "--purpose",
            "checkpoint",
            "--dry-run",
        ];
        args.extend(more);
        let (code, out, err) = f.c3(&args);
        (code, format!("{out}{err}"))
    };
    let smoke = || f.ok(&["maintain", "--smoke", "--engine", "codex", "--dry-run"]);
    let by_thread = ["--mode", "resume", "--thread", thread];
    let config_only = ["--provider", "zai-codex", "--model", "glm-5.4"];
    assert!(smoke().contains("target zai"), "{}", smoke());
    for args in [&by_thread[..], &config_only] {
        let (_, said) = consult(args);
        assert!(
            !said.contains("switched off") && !said.contains("is inactive"),
            "{said}"
        );
    }

    f.ok(&["roster", "off", "glm-plan", "--why", "ended"]);
    let (code, said) = consult(&by_thread);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("reviewer 'zai' is inactive"), "{said}");
    let (code, said) = consult(&config_only);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains(
            "'zai-codex' reaches api.z.ai, the endpoint of roster entry #1, which is switched off"
        ),
        "{said}"
    );
    assert!(smoke().contains("target third::gpt-6"), "{}", smoke());
    let rows = f.ok(&["providers"]);
    assert!(!rows.contains("zai-codex"), "{rows}");
    // a roster that does not load cannot say what is off
    std::fs::write(&f.roster, "{").unwrap();
    assert!(smoke().contains("no smoke target"), "{}", smoke());
}

/// A label with two entries: the one that is on is used, whichever comes first; a named model that is
/// off stays refused.
#[test]
fn of_two_entries_with_one_label_the_active_one_runs() {
    let text = r#"{"roster_version":1,"reviewers":[
        {"provider":"third","model":"gpt-6","auth":"none","plan":"one-plan"},
        {"provider":"third","model":"gpt-7","auth":"none","plan":"two-plan"}
    ]}"#;
    let f = Fixture::new("dup", text, 9);
    f.ok(&["roster", "off", "one-plan", "--why", "w"]);
    let args = [
        "consult",
        "--task",
        "t",
        "--prompt",
        "x",
        "--purpose",
        "checkpoint",
        "--native-effort",
        "high",
        "--dry-run",
        "--provider",
        "third",
    ];
    let out = f.ok(&args);
    assert!(out.contains("third :: gpt-7"), "{out}");
    let (code, _, err) = f.c3(&[&args[..], &["--model", "gpt-6"]].concat());
    assert_eq!(code, 1);
    assert!(err.contains("reviewer 'third' is inactive"), "{err}");
}

const TOKEN_PLAN: &str = "https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1";
const CODING_PLAN: &str = "https://coding.dashscope.aliyuncs.com/v1";

/// A direct run that names the endpoint of a plan that is off by its flags is refused before the CLI
/// is started; another plan's endpoint is not.
#[test]
fn a_named_endpoint_of_a_plan_that_is_off_is_refused_before_anything_starts() {
    for engine in ["qwen", "mimo"] {
        let (off_url, on_url, model) = if engine == "qwen" {
            (TOKEN_PLAN, CODING_PLAN, "qwen4-max")
        } else {
            (
                "https://token-plan-ams.xiaomimimo.com/v1",
                "https://token-plan-cn.xiaomimimo.com/v1",
                "mimo-v2.6-pro",
            )
        };
        let text = format!(
            r#"{{"roster_version":1,"reviewers":[
                {{"provider":"rostered","engine":"{engine}","model":"{model}","plan":"the-plan","auth":"endpoint",
                  "endpoint":{{"base_url":"{off_url}","env_key":"C3_NO_SUCH_KEY"}}}},
                {{"provider":"third","model":"gpt-6","auth":"none"}}
            ],"ext":{{"c3":{{"inactive":["the-plan"]}}}}}}"#
        );
        let f = Fixture::new(&format!("named-{engine}"), &text, 9);
        let run = |url: &str| {
            let spec = c3_core::lineage::engine_spec(engine).unwrap();
            let args = [
                "consult",
                "--task",
                "t",
                "--prompt",
                "x",
                "--purpose",
                "checkpoint",
                "--dry-run",
                "--engine",
                engine,
                "--provider",
                "unlisted",
                "--model",
                model,
                "--base-url",
                url,
                "--key-env",
                "C3_NO_SUCH_KEY",
            ];
            let out = f.cmd(&args).env(spec.exe_env, &f.fake).output().unwrap();
            let (_, out, err) = texts(out);
            format!("{out}{err}")
        };
        let said = run(off_url);
        assert!(
            said.contains("the endpoint of roster entry #1, which is switched off"),
            "{said}"
        );
        assert!(!f.base.join("started.log").exists(), "{engine} was started");
        let said = run(on_url);
        assert!(!said.contains("switched off"), "{said}");
    }
}

/// An off qwen entry that uses the CLI's own sign-in is compared by the host its settings name for the
/// model; a settings file that cannot be read judges nothing.
#[test]
fn an_off_qwen_sign_in_is_known_by_the_host_of_its_settings() {
    let text = r#"{"roster_version":1,"reviewers":[
        {"provider":"qwen","engine":"qwen","model":"qwen4-max","plan":"the-plan"},
        {"provider":"third","model":"gpt-6","auth":"none"}
    ],"ext":{"c3":{"inactive":["the-plan"]}}}"#;
    let f = Fixture::new("qwen-login", text, 9);
    let config = f.home.join("config.toml");
    let mut toml = std::fs::read_to_string(&config).unwrap();
    toml.push_str(&format!(
        "\n[model_providers.ali]\nbase_url = \"{TOKEN_PLAN}\"\nwire_api = \"responses\"\nenv_key = \"C3_NO_SUCH_KEY\"\n"
    ));
    std::fs::write(&config, toml).unwrap();
    let settings = f.user.join(".qwen").join("settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let sign_in = |url: &str| {
        let v = serde_json::json!({
            "$version": 4,
            "security": {"auth": {"selectedType": "openai"}},
            "modelProviders": {"openai": [
                {"id": "qwen4-max", "baseUrl": url, "envKey": "BAILIAN_TOKEN_PLAN_API_KEY"}
            ]}
        });
        std::fs::write(&settings, v.to_string()).unwrap();
    };
    let consult = |more: &[&str]| {
        let base = [
            "consult",
            "--task",
            "t",
            "--prompt",
            "x",
            "--purpose",
            "checkpoint",
            "--dry-run",
            "--model",
            "qwen4-max",
            "--provider",
        ];
        let (_, out, err) = f.c3(&[&base[..], more].concat());
        format!("{out}{err}")
    };
    let smoke = || f.ok(&["maintain", "--smoke", "--engine", "codex", "--dry-run"]);
    const OFF: &str = "the endpoint of roster entry #1, which is switched off";
    sign_in(TOKEN_PLAN);
    assert!(consult(&["ali"]).contains(OFF), "{}", consult(&["ali"]));
    assert!(!smoke().contains("target ali"), "{}", smoke());
    // the same sign-in under a label the roster does not have
    let direct = ["unlisted", "--engine", "qwen"];
    assert!(consult(&direct).contains(OFF), "{}", consult(&direct));
    sign_in(CODING_PLAN);
    assert!(!consult(&["ali"]).contains(OFF), "{}", consult(&["ali"]));
    assert!(smoke().contains("target ali"), "{}", smoke());
    std::fs::write(&settings, "not json").unwrap();
    assert!(!consult(&["ali"]).contains(OFF));
}

/// A worker of a label that is on, asked for a model whose sign-in leads to the endpoint of another
/// label's entry that is off, is not started.
#[test]
fn a_qwen_worker_does_not_reach_an_off_endpoint_through_another_label() {
    let text = r#"{"roster_version":1,"reviewers":[
        {"provider":"one","engine":"qwen","model":"m1","plan":"p1","roles":["worker"]},
        {"provider":"two","engine":"qwen","model":"m2","plan":"p2","roles":["worker"]}
    ],"ext":{"c3":{"inactive":["p2"]}}}"#;
    let f = Fixture::new("qwen-worker", text, 9);
    let settings = f.user.join(".qwen").join("settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let work = |host_of_m2: &str| {
        let v = serde_json::json!({
            "$version": 4,
            "security": {"auth": {"selectedType": "openai"}},
            "modelProviders": {"openai": [
                {"id": "m1", "baseUrl": CODING_PLAN, "envKey": "BAILIAN_TOKEN_PLAN_API_KEY"},
                {"id": "m2", "baseUrl": host_of_m2, "envKey": "BAILIAN_TOKEN_PLAN_API_KEY"}
            ]}
        });
        std::fs::write(&settings, v.to_string()).unwrap();
        let brief = f.user.join("brief.md");
        std::fs::write(&brief, "x").unwrap();
        let brief = brief.to_string_lossy().into_owned();
        let args = ["work", "--task", "t", "--provider", "one", "--model", "m2"];
        // no CLI is there: a run that is let through ends at its launcher
        let (_, out, err) = texts(
            f.cmd(&[&args[..], &["--isolate", "--brief", &brief]].concat())
                .env("CODEX_CONSULT_QWEN_EXE", f.user.join("no-qwen"))
                .output()
                .unwrap(),
        );
        format!("{out}{err}")
    };
    const OFF: &str = "the endpoint of roster entry #2, which is switched off";
    let said = work(TOKEN_PLAN);
    assert!(said.contains(OFF), "{said}");
    // the same host as the label's own entry: that plan is on
    let said = work(CODING_PLAN);
    assert!(!said.contains("switched off"), "{said}");
}

fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn the_session_start_names_what_is_off_and_a_child_switches_nothing() {
    let f = Fixture::new("hook", &roster(""), 9);
    let line = |out: &str| {
        out.lines()
            .find(|l| l.contains("switched off in the roster"))
            .map(String::from)
    };
    assert_eq!(line(&f.ok(&["hook"])), None);
    f.ok(&["roster", "off", "nat", "--why", "w"]);
    let out = f.ok(&["hook"]);
    assert_eq!(
        line(&out).as_deref(),
        Some("c3: 1 switched off in the roster (c3 roster): nat")
    );
    assert!(out.lines().all(|l| l.chars().count() <= 400), "{out}");

    let before = f.text();
    let child = |args: &[&str]| {
        texts(
            f.cmd(args)
                .env("C3_CHILD", "1")
                .env("C3_CHILD_ROLE", "reviewer")
                .output()
                .unwrap(),
        )
    };
    for args in [
        &["roster", "off", "third", "--why", "w"][..],
        &["roster", "on", "nat"],
    ] {
        let (code, out, err) = child(args);
        assert_eq!((code, out.as_str()), (1, ""), "{err}");
        assert!(err.contains("c3 roster off/on"), "{err}");
    }
    assert_eq!(f.text(), before);
    assert_eq!(child(&["roster"]).0, 0, "a child may look");
    assert_eq!(child(&["hook"]).1, "", "and its hook stays silent");
}

#[test]
fn the_doctor_warns_of_a_route_under_the_bare_name_of_another_lab() {
    let text = r#"{"roster_version":1,"reviewers":[
        {"provider":"deepseek","model":"deepseek-v4-1-flash"},
        {"provider":"deepseek-codex","model":"deepseek-v5"}
    ]}"#;
    let f = Fixture::new("doctor", text, 9);
    let (_, out, _) = f.c3(&["doctor"]);
    let warned: Vec<&str> = out
        .lines()
        .filter(|l| l.contains("roster entry #"))
        .collect();
    assert_eq!(warned.len(), 1, "{out}");
    assert!(
        warned[0].starts_with(
            "[warn] roster entry #1 'deepseek' reaches that lab's model through codex"
        ),
        "{}",
        warned[0]
    );
    assert_eq!(f.text(), text, "C3 renames nothing");
}

// ------------------------------------------------------------------ the roster of one session

/// #1 and #2 under one label (#2 on request), #3, and #4 with a reserve; #3 and #4 may work.
const SESSION: &str = r#"{
  "roster_version": 1,
  "reviewers": [
    {"provider": "nat-route", "model": "gpt-6", "plan": "nat", "lab": "lab-a", "auth": "none"},
    {"provider": "nat-route", "model": "gpt-6-big", "lab": "lab-b", "auth": "none", "ext": {"on_request": true}},
    {"provider": "spare", "model": "gpt-6", "lab": "lab-c", "auth": "none", "roles": ["worker"]},
    {"provider": "third", "model": "gpt-6", "plan": "third-plan", "lab": "lab-d", "auth": "none", "roles": ["worker"], "ext": {"reserve_percent": 15}}
  ]
}
"#;

impl Fixture {
    /// `c3 <args>` as the session `id` of a Claude Code host.
    fn of_session(&self, id: &str, args: &[&str]) -> (i32, String, String) {
        texts(
            self.cmd(args)
                .env("CLAUDECODE", "1")
                .env("CLAUDE_CODE_SESSION_ID", id)
                .env("C3_HOST_MODEL", "off")
                .output()
                .unwrap(),
        )
    }

    /// The dry run of a consultation on `purpose`: (exit code, stdout, stderr).
    fn plan(&self, purpose: &str, more: &[&str]) -> (i32, String, String) {
        let mut args = vec!["consult", "--task", "t", "--prompt", "x"];
        args.extend(["--purpose", purpose, "--native-effort", "high", "--dry-run"]);
        args.extend(more);
        self.c3(&args)
    }

    /// The reviewer a dry run would take.
    fn seat(&self, purpose: &str, more: &[&str]) -> String {
        let (code, out, err) = self.plan(purpose, more);
        assert_eq!(code, 0, "{out}{err}");
        out.lines()
            .find(|l| l.starts_with("reviewer "))
            .unwrap_or_else(|| panic!("{out}"))
            .to_string()
    }

    fn overlay_files(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let Ok(projects) = std::fs::read_dir(self.home.join("c3").join("roster-sessions")) else {
            return out;
        };
        for p in projects.flatten() {
            for f in std::fs::read_dir(p.path()).unwrap().flatten() {
                if f.path().extension().is_some_and(|e| e == "json") {
                    out.push(f.path());
                }
            }
        }
        out
    }
}

#[test]
fn only_these_holds_on_every_path_and_leaves_the_roster_file_alone() {
    let f = Fixture::new("only", SESSION, 9);
    let said = f.ok(&["roster", "session", "only", "#3", "third"]);
    let line =
        "roster session: only #3 spare, #4 third (bound to this project, no session id was known)";
    assert!(said.starts_with(line), "{said}");
    assert_eq!(f.text(), SESSION);
    let git = Command::new("git")
        .arg("-C")
        .arg(&f.repo)
        .args(["status", "--porcelain"])
        .output()
        .unwrap();
    assert!(git.stdout.is_empty(), "nothing lies in the repository");

    // the bare default, drawn (checkpoint) and walked (acceptance)
    for seed in ["a", "b", "c", "d", "e", "f"] {
        let seat = f.seat("checkpoint", &["--panel-seed", seed]);
        assert!(!seat.contains("nat-route"), "{seat}");
    }
    assert!(f.seat("acceptance", &[]).contains("spare :: gpt-6"));
    // the panel, --panel-all included
    // (a checkpoint's plain panel is one seat)
    for (all, seats) in [("--panel", 1), ("--panel-all", 2)] {
        let (code, out, err) = f.plan("checkpoint", &[all]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.contains("Roster session: only #3"), "{out}");
        for n in [1, 2] {
            let head = format!("  #{n} ");
            let row = out.lines().find(|l| l.starts_with(&head)).unwrap();
            assert!(
                row.contains("skipped: outside this session's roster"),
                "{row}"
            );
        }
        assert_eq!(out.matches(" - member, ").count(), seats, "{out}");
    }
    // --require, on a panel and on a single run
    for more in [
        &["--panel", "--require", "#1"][..],
        &["--provider", "spare", "--require", "#1"],
    ] {
        let (code, out, err) = f.plan("checkpoint", more);
        assert_eq!(code, 1, "{out}{err}");
        assert!(
            err.contains("'#1' is outside this session's roster")
                && err.contains("only #3 spare, #4 third"),
            "{err}"
        );
        assert_eq!(err.trim().lines().count(), 1, "{err}");
    }
    // the explicit word runs, and says so
    for more in [
        &["--provider", "nat-route"][..],
        &["--provider", "nat-route", "--model", "gpt-6"],
    ] {
        let (code, out, err) = f.plan("checkpoint", more);
        assert_eq!(code, 0, "{err}");
        assert!(
            out.contains("nat-route :: gpt-6 is outside this session's roster"),
            "{out}"
        );
        assert!(out.contains("Roster session: only #3"), "{out}");
    }
    let (_, out, _) = f.plan("checkpoint", &["--provider", "spare"]);
    assert!(!out.contains("is outside this session's roster"), "{out}");
    // seen everywhere
    for args in [&["providers"][..], &["providers", "--short"]] {
        let out = f.ok(args);
        assert!(out.lines().any(|l| l == line), "{out}");
    }
    let short: serde_json::Value =
        serde_json::from_str(&f.ok(&["providers", "--short", "--json"])).unwrap();
    assert_eq!(short["roster_session"], line);
    assert!(f.ok(&["hook"]).contains(line));
    let explain = f.ok(&["router", "explain", "--purpose", "checkpoint"]);
    assert_eq!(
        explain.matches("[outside this session]").count(),
        2,
        "{explain}"
    );

    assert!(f.ok(&["roster", "session", "clear"]).contains("cleared"));
    assert!(f.overlay_files().is_empty());
    assert!(f.seat("acceptance", &[]).contains("nat-route :: gpt-6"));
    assert!(!f.ok(&["providers", "--short"]).contains("roster session"));
}

#[test]
fn a_named_model_outside_the_session_runs_with_a_warning() {
    let text = SESSION.replace(
        "\"nat-route\", \"model\": \"gpt-6\"",
        "\"nat-route\", \"model\": \"gpt-6-old\"",
    );
    let f = Fixture::new("model", &text, 9);
    f.ok(&["roster", "session", "only", "spare"]);
    let (code, out, err) = f.plan("checkpoint", &["--model", "gpt-6-old"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("nat-route :: gpt-6-old"), "{out}");
    assert!(
        out.contains("gpt-6-old is outside this session's roster"),
        "{out}"
    );
    // a model an entry of the session has stays inside it
    let seat = f.seat("checkpoint", &["--model", "gpt-6", "--panel-seed", "z"]);
    assert!(seat.contains("spare :: gpt-6"), "{seat}");
}

#[test]
fn also_lets_an_on_request_entry_sit_and_lifts_nothing_else() {
    let f = Fixture::new("also", SESSION, 9);
    // a label takes what does not run on request, and says what it left out
    let said = f.ok(&["roster", "session", "only", "nat-route"]);
    assert!(said.contains("only #1 nat-route ("), "{said}");
    assert!(said.contains("left out, they run on request: #2"), "{said}");
    let said = f.ok(&["roster", "session", "also", "#2"]);
    assert!(
        said.contains("only #1 nat-route and also #2 nat-route"),
        "{said}"
    );
    assert!(f.panel_row(2).unwrap().contains(" - member, "));
    f.ok(&["roster", "session", "clear"]);
    assert!(f.panel_row(2).unwrap().contains("on request only"));
    // without `only` it widens the whole roster
    f.ok(&["roster", "session", "also", "nat-route :: gpt-6-big"]);
    let (_, out, _) = f.plan("checkpoint", &["--panel-all"]);
    assert_eq!(out.matches(" - member, ").count(), 4, "{out}");
    f.ok(&["roster", "session", "clear"]);
    let (code, _, err) = f.c3(&["roster", "session", "also", "spare"]);
    assert!(code == 1 && err.contains("nothing to add"), "{err}");
    assert!(f.overlay_files().is_empty());

    // a protected entry keeps its reserve, and an empty result names the session's roster
    let resets = (chrono::Utc::now() + chrono::Duration::days(3))
        .format("%Y-%m-%dT%H:%MZ")
        .to_string();
    f.ok(&[
        "budget",
        "set",
        "third-plan",
        "--window",
        "week",
        "--used",
        "90%",
        "--resets",
        &resets,
    ]);
    f.ok(&["roster", "session", "only", "#4"]);
    f.ok(&["roster", "session", "also", "#4"]);
    for more in [&[][..], &["--panel"]] {
        let (code, out, err) = f.plan("checkpoint", more);
        assert_eq!(code, 1, "{out}{err}");
        assert!(
            err.contains("kept for acceptance") && err.contains("only #4 third"),
            "{err}"
        );
    }
    // nor is what is switched off switched on
    f.ok(&["roster", "off", "--label", "spare", "--why", "w"]);
    let (code, _, err) = f.c3(&["roster", "session", "also", "#3"]);
    assert!(code == 1 && err.contains("switched off"), "{err}");
}

#[test]
fn the_roles_of_a_session_part_review_advice_and_work() {
    let f = Fixture::new("roles", SESSION, 9);
    f.ok(&["roster", "session", "role", "reviewer", "#3"]);
    f.ok(&["roster", "session", "role", "advisor", "#1"]);
    let said = f.ok(&["roster", "session", "role", "worker", "third"]);
    assert!(
        said.contains("reviewer #3 spare; advisor #1 nat-route; worker #4 third"),
        "{said}"
    );
    for purpose in ["checkpoint", "diff-review", "acceptance"] {
        assert!(f.seat(purpose, &[]).contains("spare :: gpt-6"), "{purpose}");
    }
    for purpose in ["framing", "decision", "stuck"] {
        let seat = f.seat(purpose, &[]);
        assert!(seat.contains("nat-route :: gpt-6"), "{purpose} {seat}");
    }
    let rec: serde_json::Value =
        serde_json::from_str(&f.ok(&["work", "--recommend", "--json"])).unwrap();
    assert_eq!(rec["chosen"]["provider"], "third", "{rec}");
    assert_eq!(rec["candidates"].as_array().unwrap().len(), 1, "{rec}");
    assert!(rec["roster_session"]
        .as_str()
        .unwrap()
        .contains("worker #4"));
    let left: serde_json::Value =
        serde_json::from_str(&f.ok(&["roster", "session", "show", "--json"])).unwrap();
    assert_eq!(
        left["left"],
        serde_json::json!({"reviewer": [3], "advisor": [1], "worker": [4]})
    );

    // no worker: refused when it is set; a role nobody is left for: refused before the start
    let (code, _, err) = f.c3(&["roster", "session", "role", "worker", "#1"]);
    assert!(code == 1 && err.contains("is no worker"), "{err}");
    f.ok(&["roster", "session", "clear"]);
    f.ok(&["roster", "session", "only", "#1"]);
    let (code, _, err) = f.c3(&["work", "--recommend"]);
    assert!(
        code != 0 && err.contains("leaves nobody for the role worker"),
        "{err}"
    );
    let show = f.ok(&["roster", "session", "show"]);
    assert!(
        show.contains("work: nobody - such a run is refused unless the command names the reviewer (--provider or --model)"),
        "{show}"
    );
    f.ok(&["roster", "session", "clear"]);
    f.ok(&["roster", "session", "role", "reviewer", "#3"]);
    f.ok(&["roster", "session", "only", "#1"]);
    for more in [&[][..], &["--panel"]] {
        let (code, _, err) = f.plan("checkpoint", more);
        assert_eq!(code, 1);
        assert!(err.contains("leaves nobody for the role reviewer"), "{err}");
    }
    assert!(f.seat("framing", &[]).contains("nat-route :: gpt-6"));
    let (code, _, err) = f.c3(&["roster", "session", "role", "advisor", "#3"]);
    assert!(
        code == 1 && err.contains("outside this session's `only`"),
        "{err}"
    );
}

/// The stand-in of a primary this session leaves out runs; one the session leaves out does not.
#[test]
fn a_stand_in_runs_when_the_session_leaves_its_primary_out() {
    let f = Fixture::new("session-standin", &roster(""), 9);
    f.ok(&["roster", "session", "only", "spare"]);
    assert!(f.walk().contains("spare :: gpt-6"), "{}", f.walk());
    let row = f.panel_row(2).unwrap();
    assert!(row.contains(" - member, "), "{row}");
    f.ok(&["roster", "off", "nat", "--why", "w"]);
    f.ok(&["roster", "session", "only", "third"]);
    assert!(f.walk().contains("third :: gpt-6"), "{}", f.walk());
}

#[test]
fn what_the_roster_file_requires_gives_way_to_the_session_and_is_said() {
    let text = SESSION.replace(
        "\n  ]\n}",
        "\n  ],\n  \"require\": {\"acceptance\": [\"#1\"]}\n}",
    );
    let f = Fixture::new("require", &text, 9);
    let (_, out, _) = f.plan("acceptance", &["--panel", "--panel-size", "1"]);
    assert!(out.contains(", required"), "{out}");
    f.ok(&["roster", "session", "only", "#3"]);
    let (code, out, err) = f.plan("acceptance", &["--panel", "--panel-size", "1"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!out.contains(", required"), "{out}");
    assert!(
        out.contains("WARNING: the roster file requires '#1' on acceptance"),
        "{out}"
    );
}

#[test]
fn it_holds_for_its_own_session_and_a_call_without_an_id_is_told() {
    let f = Fixture::new("session-id", SESSION, 9);
    let (code, said, err) = f.of_session("one", &["roster", "session", "only", "#3"]);
    assert_eq!(code, 0, "{err}");
    assert!(said.contains("(this claude-code session)"), "{said}");
    let short = |id: &str| f.of_session(id, &["providers", "--short"]).1;
    assert!(short("one").contains("roster session: only #3 spare"));
    assert!(!short("two").contains("roster session"), "{}", short("two"));
    let none = f.ok(&["providers", "--short"]);
    assert!(
        none.contains("1 session(s) of this project have a roster of their own"),
        "{none}"
    );
    // the one bound to the project holds for a session without one of its own
    f.ok(&["roster", "session", "only", "#1"]);
    assert!(short("two").contains("only #1 nat-route (bound to this project"));
    assert!(short("one").contains("only #3 spare"));
    // clear ends the session's own; the project's holds on, for this one too, and is named
    let clear = |id: &str, more: &[&str]| {
        let mut args = vec!["roster", "session", "clear"];
        args.extend(more);
        let (code, out, err) = f.of_session(id, &args);
        assert_eq!(code, 0, "{err}");
        out
    };
    let said = clear("one", &[]);
    assert!(
        said.contains("still holds here: only #1 nat-route")
            && said.contains("`c3 roster session clear --project`"),
        "{said}"
    );
    assert!(short("one").contains("only #1 nat-route (bound to this project"));
    assert!(short("two").contains("only #1 nat-route (bound to this project"));
    // --project ends the shared one and leaves a session its own
    let said = clear("two", &["--project"]);
    assert!(said.contains("the whole roster is in force"), "{said}");
    assert!(!short("one").contains("only #"), "{}", short("one"));
    f.of_session("one", &["roster", "session", "only", "#3"]);
    f.ok(&["roster", "session", "only", "#1"]);
    let said = clear("one", &["--project"]);
    assert!(said.contains("own still holds: only #3 spare"), "{said}");
    assert!(short("one").contains("only #3 spare"));
    assert!(!short("two").contains("only #"), "{}", short("two"));
}

/// The first edit of a session copies the project's roster into its own; --project edits the shared.
#[test]
fn a_session_edits_its_own_copy_of_the_projects_roster() {
    let f = Fixture::new("copy", SESSION, 9);
    let edit = |id: &str, args: &[&str]| {
        let mut all = vec!["roster", "session"];
        all.extend(args);
        let (code, out, err) = f.of_session(id, &all);
        assert_eq!(code, 0, "{err}");
        out
    };
    let short = |id: &str| f.of_session(id, &["providers", "--short"]).1;
    let copied = "copied from the roster bound to this project";
    f.ok(&["roster", "session", "only", "#1", "#3"]);
    f.ok(&["roster", "session", "role", "worker", "#3"]);
    let shared = "only #1 nat-route, #3 spare; worker #3 spare (bound to this project";
    assert!(short("one").contains(shared) && short("two").contains(shared));

    let said = edit("one", &["also", "#4"]);
    let own = "only #1 nat-route, #3 spare and also #4 third; worker #3 spare (this claude-code";
    assert!(said.contains(own) && said.contains(copied), "{said}");
    assert!(short("one").contains(own), "{}", short("one"));
    assert!(short("two").contains(shared), "{}", short("two"));
    // the next edit is of its own file
    let said = edit("one", &["role", "reviewer", "#4"]);
    assert!(!said.contains(copied), "{said}");
    assert!(short("two").contains(shared), "{}", short("two"));

    let said = edit("one", &["only", "--project", "#1"]);
    assert!(
        said.contains("only #1 nat-route; worker #3 spare (bound to this project")
            && said.contains("a roster of its own, which holds here instead"),
        "{said}"
    );
    assert!(short("two").contains("only #1 nat-route; worker #3 spare (bound"));
    assert!(short("one").contains("reviewer #4 third"));
    let said = edit("two", &["role", "reviewer", "#1", "--project"]);
    assert!(!said.contains(copied), "{said}");
    assert_eq!(f.overlay_files().len(), 2);
}

/// A label with one entry inside the session's roster and one outside.
#[test]
fn a_label_half_outside_the_session_is_refused_or_said() {
    let text = SESSION
        .replace(", \"ext\": {\"on_request\": true}", "")
        .replace(
            "\n  ]\n}",
            "\n  ],\n  \"require\": {\"acceptance\": [\"nat-route\"]}\n}",
        );
    let f = Fixture::new("half", &text, 9);
    f.ok(&["roster", "session", "only", "#1", "#3"]);
    for more in [
        &["--panel", "--require", "nat-route"][..],
        &["--provider", "spare", "--require", "nat-route"],
    ] {
        let (code, out, err) = f.plan("checkpoint", more);
        assert_eq!(code, 1, "{out}{err}");
        assert!(
            err.contains("'nat-route' names #2, which is outside this session's roster"),
            "{err}"
        );
    }
    let (code, out, err) = f.plan("acceptance", &["--panel", "--panel-size", "1"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("WARNING: the roster file requires 'nat-route' on acceptance, and this session's roster leaves #2 out"),
        "{out}"
    );
    let row = out.lines().find(|l| l.starts_with("  #1 ")).unwrap();
    assert!(
        row.contains("member") && row.contains(", required"),
        "{row}"
    );
}

/// A project folder without a canonical name: nothing is kept under it, and a reader says so.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_resolved_keeps_no_session_roster() {
    let f = Fixture::new("gone", SESSION, 9);
    let gone = |args: &[&str]| {
        let dir = f.base.join("gone");
        std::fs::create_dir_all(&dir).unwrap();
        let plain = f.cmd(args);
        let mut cmd = Command::new("sh");
        cmd.env_clear()
            .envs(plain.get_envs().filter_map(|(k, v)| Some((k, v?))))
            .current_dir(&dir)
            .args(["-c", "rmdir \"$0\" && exec \"$@\""])
            .arg(&dir)
            .arg(plain.get_program())
            .args(plain.get_args())
            .stdin(Stdio::null());
        texts(cmd.output().unwrap())
    };
    let (code, out, err) = gone(&["roster", "session", "only", "#3"]);
    assert!(
        code == 1 && err.contains("cannot be resolved"),
        "{out}{err}"
    );
    assert!(f.overlay_files().is_empty());
    let (_, out, err) = gone(&["providers", "--short"]);
    assert_eq!(out.matches("cannot be resolved").count(), 1, "{out}{err}");
}

/// A use that cannot be noted is said by the run: its 12 hours do not start again.
#[cfg(unix)]
#[test]
fn a_run_that_cannot_note_its_use_says_so() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new("stamp", SESSION, 9);
    f.ok(&["roster", "session", "only", "#3"]);
    let dir = f.overlay_files()[0].parent().unwrap().to_path_buf();
    let mode = |m| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m)).unwrap();
    let recommend = ["work", "--recommend"];
    assert!(!f.c3(&recommend).2.contains("could not be noted"));
    mode(0o555);
    let (code, out, err) = f.c3(&recommend);
    mode(0o755);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("roster session: only #3"), "{out}");
    assert_eq!(err.matches("could not be noted").count(), 1, "{err}");
}

#[test]
fn it_ends_after_twelve_hours_without_a_run_and_says_so_once() {
    let f = Fixture::new("expiry", SESSION, 9);
    let t0 = chrono::DateTime::parse_from_rfc3339("2026-12-30T08:00:00+00:00").unwrap();
    let at = |hours: i64, args: &[&str]| {
        let t = (t0 + chrono::Duration::hours(hours)).format("%Y-%m-%dT%H:%M:%SZ");
        texts(
            f.cmd(args)
                .env("CODEX_CONSULT_NOW", t.to_string())
                .env("CODEX_CONSULT_TEST_MODE", "1")
                .output()
                .unwrap(),
        )
    };
    let recommend = ["work", "--recommend"];
    at(0, &["roster", "session", "only", "#3"]);
    assert!(at(11, &recommend).1.contains("roster session: only #3"));
    // a look is no use of it, a run is: 11 + 12 hours
    assert!(at(22, &["providers", "--short"]).1.contains("only #3"));
    let (_, out, err) = at(24, &["roster", "session", "show"]);
    assert!(out.contains("ended after 12 hours"), "{out}{err}");
    assert_eq!(f.overlay_files().len(), 1, "a look removes nothing");
    let (_, out, err) = at(24, &recommend);
    assert!(!out.contains("roster session"), "{out}");
    assert!(
        err.contains("ended after 12 hours") && err.contains("only #3 spare"),
        "{err}"
    );
    assert!(f.overlay_files().is_empty());
    assert!(!at(24, &recommend).2.contains("ended"));
}

#[test]
fn an_unreadable_session_roster_refuses_and_a_child_changes_none() {
    let f = Fixture::new("unreadable", SESSION, 9);
    f.ok(&["roster", "session", "only", "#3"]);
    let child = |args: &[&str]| texts(f.cmd(args).env("C3_CHILD", "1").output().unwrap());
    for args in [
        &["roster", "session", "only", "#1"][..],
        &["roster", "session", "also", "#2"],
        &["roster", "session", "role", "worker", "#3"],
        &["roster", "session", "clear"],
    ] {
        let (code, _, err) = child(args);
        assert!(code == 1 && err.contains("c3 roster session"), "{err}");
    }
    assert!(child(&["roster", "session", "show"]).1.contains("only #3"));

    let file = f.overlay_files().remove(0);
    let good = std::fs::read_to_string(&file).unwrap();
    for bad in [
        "{".to_string(),
        good.replace("\"version\": 1", "\"version\": 2"),
        good.replace("\"also\"", "\"except\""),
        good.replace("\"project\": \"", "\"project\": \"other"),
    ] {
        std::fs::write(&file, bad).unwrap();
        let at = file.display().to_string();
        for (code, out, err) in [
            f.plan("checkpoint", &[]),
            f.plan("checkpoint", &["--panel"]),
            f.c3(&["work", "--recommend"]),
            f.c3(&["roster", "session", "show"]),
            f.c3(&["roster", "session", "also", "#2"]),
        ] {
            assert_ne!(code, 0, "{out}");
            assert!(err.contains(&at) && err.contains("cannot be read"), "{err}");
        }
        let shown = f.ok(&["providers", "--short"]);
        assert!(shown.contains("cannot be read"), "{shown}");
    }
    f.ok(&["roster", "session", "clear"]);
    assert_eq!(f.plan("checkpoint", &[]).0, 0);
}

/// An entry that changed since is not the one that was named: it stays outside.
#[test]
fn a_name_follows_its_entry_through_an_edit_of_the_roster() {
    let f = Fixture::new("edited", SESSION, 9);
    f.ok(&["roster", "session", "only", "#3"]);
    // #1 is gone: `spare` moved to #2
    let mut v: serde_json::Value = serde_json::from_str(SESSION).unwrap();
    v["reviewers"].as_array_mut().unwrap().remove(0);
    std::fs::write(&f.roster, v.to_string()).unwrap();
    assert!(f.ok(&["providers", "--short"]).contains("only #2 spare"));
    assert!(f.seat("acceptance", &[]).contains("spare :: gpt-6"));
    v["reviewers"][1]["model"] = "gpt-7".into();
    std::fs::write(&f.roster, v.to_string()).unwrap();
    let (code, _, err) = f.plan("acceptance", &[]);
    assert_eq!(code, 1);
    assert!(
        err.contains("only nobody; 1 name(s) no longer in the roster"),
        "{err}"
    );
}

/// The records of real runs with a launcher that answers nothing: single, detached, panel, worker.
#[test]
fn the_records_of_a_run_carry_the_session_roster() {
    let f = Fixture::new("records", SESSION, 9);
    f.ok(&["roster", "session", "only", "#3", "#4"]);
    let line = "only #3 spare, #4 third";
    let run = |task: &str, more: &[&str]| {
        let mut args = vec!["consult", "--task", task, "--prompt", "x"];
        args.extend(["--purpose", "checkpoint", "--native-effort", "high"]);
        args.extend(["--skip-preflight", "--timeout-sec", "60"]);
        args.extend(more);
        let (_, out, err) = f.c3(&args);
        format!("{out}{err}")
    };
    let sessions = |task: &str| -> Vec<serde_json::Value> {
        let text = std::fs::read_to_string(f.repo.join(".collab").join(task).join("sessions.json"))
            .unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let consults = v["codex"]["consults"].as_array().unwrap();
        consults
            .iter()
            .map(|c| c["roster"]["session"].clone())
            .collect()
    };
    let out = run("one", &[]);
    assert!(out.contains(&format!("Roster session: {line}")), "{out}");
    let recorded = sessions("one");
    assert_eq!(recorded.len(), 1, "{out}");
    assert_eq!(recorded[0]["only"], serde_json::json!([3, 4]));
    assert_eq!(recorded[0]["bound"], "project");
    let out = run("many", &["--panel", "--panel-size", "2"]);
    assert!(out.contains(&format!("Roster session: {line}")), "{out}");
    let recorded = sessions("many");
    assert_eq!(recorded.len(), 2, "{out}");
    assert!(recorded
        .iter()
        .all(|r| r["only"] == serde_json::json!([3, 4])));
    let handoffs = f.repo.join(".collab").join("many").join("handoffs");
    let replies: Vec<String> = std::fs::read_dir(handoffs)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "md"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    assert!(
        replies
            .iter()
            .any(|t| t.contains("Roster session: only #3")),
        "{replies:?}"
    );

    std::fs::write(f.repo.join("brief.md"), "do it\n").unwrap();
    for (task, provider, model, warned) in [
        ("w-in", "spare", "", false),
        ("w-other-model", "spare", "gpt-9", true),
    ] {
        let mut args = vec!["work", "--task", task, "--provider", provider];
        args.extend(["--brief", "brief.md", "--timeout-sec", "60"]);
        if !model.is_empty() {
            args.extend(["--model", model]);
        }
        let (_, out, err) = f.c3(&args);
        assert!(
            out.contains(&format!("roster session: {line}")),
            "{out}{err}"
        );
        assert_eq!(
            err.contains("is outside this session's roster"),
            warned,
            "{err}"
        );
        let work = f.repo.join(".collab").join(task).join("work");
        let rec = std::fs::read_dir(&work)
            .unwrap()
            .flatten()
            .map(|e| e.path().join("run.json"))
            .find(|p| p.is_file())
            .unwrap();
        let rec: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(rec).unwrap()).unwrap();
        assert!(
            rec["roster_session"].as_str().unwrap().contains(line),
            "{rec}"
        );
    }
}
