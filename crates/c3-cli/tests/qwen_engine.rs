//! End-to-end tests of the `qwen` engine (`crates/c3/src/engines/qwen.rs`) against
//! `tests/fixtures/fake-qwen.{cmd,ps1}`. Never launches the real `qwen` CLI.
//!
//! The cases: argv and child environment in both modes (no key variable in login mode), a new turn
//! and a resume, each failure class, the init guard (a tool, an MCP server, a model fallback, no
//! init event), a timeout with partial output, the billing guard, the private home that is never
//! adopted and its planted layers, the zero-read guard, a write attempt and the version probe.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

const FAKE_CMD: &str = include_str!("fixtures/fake-qwen.cmd");
const FAKE_PS1: &str = include_str!("fixtures/fake-qwen.ps1");
const ADVISE: &str = r#"{"schema_version":"1","verdict":"ADVISE","verdict_reason":"checked qwen","reply_markdown":"reviewed","findings":[],"prior_findings":[],"unproven":[],"first_run_checklist":[]}"#;

/// The Token Plan endpoint a direct run names (never contacted: the CLI is the fake).
const BASE_URL: &str = "https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1";
/// The NAME of the key variable the tests set (its value is a dummy, never a key).
const KEY_ENV: &str = "QWEN_TEST_KEY_VAR";
/// The dummy value of [`KEY_ENV`] - it must never appear in a record C3 writes.
const KEY_VALUE: &str = "dummy-qwen-test-value";
/// The dummy value a fabricated user settings file holds under `env` - never in a C3 record.
const FILE_VALUE: &str = "dummy-file-env-value";
const MODEL: &str = "qwen4-max";

fn c3_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_c3"))
}

fn git(repo: &Path, args: &[&str]) {
    let st = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("git on PATH");
    assert!(st.status.success(), "git {args:?}");
}

/// PATH without a directory that holds a real `qwen` launcher.
fn safe_path() -> String {
    let path = std::env::var("PATH").unwrap_or_default();
    path.split(';')
        .filter(|d| {
            !d.is_empty()
                && !["qwen", "qwen.exe", "qwen.cmd"]
                    .iter()
                    .any(|n| Path::new(d).join(n).exists())
        })
        .collect::<Vec<_>>()
        .join(";")
}

struct Env {
    repo: PathBuf,
    work: PathBuf,
    home: PathBuf,
    fake: PathBuf,
    reply: PathBuf,
    log: PathBuf,
}

fn setup(tag: &str) -> Env {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let work = std::env::temp_dir().join(format!("c3-qwen-{tag}-{}-{nanos}", std::process::id()));
    let repo = work.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    // the identity is repository-local (never --global)
    git(&repo, &["config", "user.email", "t@e.com"]);
    git(&repo, &["config", "user.name", "T"]);
    std::fs::write(repo.join("app.txt"), "one\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    std::fs::create_dir_all(repo.join(".collab").join("t").join("handoffs")).unwrap();
    let home = work.join("codexhome");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), "model = \"gpt-5.1\"\n").unwrap();
    std::fs::create_dir_all(work.join("userhome")).unwrap();
    let fake = work.join("fake-qwen.cmd");
    std::fs::write(&fake, FAKE_CMD.replace("\r\n", "\n").replace('\n', "\r\n")).unwrap();
    std::fs::write(work.join("fake-qwen.ps1"), FAKE_PS1).unwrap();
    let reply = work.join("advise.json");
    std::fs::write(&reply, ADVISE).unwrap();
    let log = work.join("argv.jsonl");
    Env {
        repo,
        work,
        home,
        fake,
        reply,
        log,
    }
}

impl Env {
    /// `c3` with a clean environment: every `C3_*`, `CODEX_CONSULT_*`, `FAKE_*`, `QWEN_*` and
    /// Alibaba key variable of the test process dropped; the codex home, the user profile and the
    /// launcher (`CODEX_CONSULT_QWEN_EXE`) point into the test's folder; the fake's knobs reach the
    /// qwen child only through the test pass prefix (its environment is an allow list).
    fn cmd(&self, args: &[&str], env: &[(&str, &str)]) -> Command {
        let mut cmd = Command::new(c3_bin());
        for (k, _) in std::env::vars() {
            let u = k.to_ascii_uppercase();
            if u.starts_with("CODEX_CONSULT_")
                || u.starts_with("FAKE_")
                || u.starts_with("C3_")
                || u.starts_with("QWEN_")
                || u.starts_with("OPENAI_")
                || u.starts_with("BAILIAN_")
                || u.starts_with("DASHSCOPE_")
                || u.starts_with("ALIBABA_")
            {
                cmd.env_remove(&k);
            }
        }
        let uh = self.work.join("userhome");
        cmd.current_dir(&self.repo)
            .env("PATH", safe_path())
            .env("CODEX_HOME", &self.home)
            .env("HOME", &uh)
            .env("USERPROFILE", &uh)
            .env(KEY_ENV, KEY_VALUE)
            .env("CODEX_CONSULT_QWEN_EXE", &self.fake)
            .env("CODEX_CONSULT_TEST_MODE", "1")
            .env("CODEX_CONSULT_ROSTER", "none")
            .env("CODEX_CONSULT_HEALTH", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_PRIORS", "off")
            .env("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "FAKE_QWEN_")
            .env("FAKE_QWEN_ARGV_LOG", &self.log)
            .env("FAKE_QWEN_REPLY", &self.reply);
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd.args(args);
        cmd
    }

    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        self.cmd(args, env).output().unwrap()
    }

    fn brief(&self) -> String {
        let rel = ".collab/t/handoffs/01-claude-b.md";
        std::fs::write(self.repo.join(rel), "# Brief\ncheck app.txt\n").unwrap();
        rel.to_string()
    }

    /// A direct qwen consultation on the ENDPOINT route (`--base-url` / `--key-env`).
    fn consult(&self, purpose: &str, extra: &[&str], env: &[(&str, &str)]) -> Output {
        self.consult_at(BASE_URL, purpose, extra, env)
    }

    fn consult_at(
        &self,
        base: &str,
        purpose: &str,
        extra: &[&str],
        env: &[(&str, &str)],
    ) -> Output {
        let brief = self.brief();
        let mut args = vec![
            "consult",
            "--task",
            "t",
            "--engine",
            "qwen",
            "--model",
            MODEL,
            "--base-url",
            base,
            "--key-env",
            KEY_ENV,
            "--purpose",
            purpose,
            "--brief",
            &brief,
            "--prompt",
            "review it",
        ];
        args.extend_from_slice(extra);
        self.run(&args, env)
    }

    /// A direct qwen consultation on the LOGIN route: no `--base-url` / `--key-env` - the qwen
    /// CLI's own sign-in (the user's settings as the lowest layer), no key variable in the child.
    fn consult_login(&self, purpose: &str, extra: &[&str], env: &[(&str, &str)]) -> Output {
        let brief = self.brief();
        let mut args = vec![
            "consult",
            "--task",
            "t",
            "--engine",
            "qwen",
            "--model",
            MODEL,
            "--purpose",
            purpose,
            "--brief",
            &brief,
            "--prompt",
            "review it",
        ];
        args.extend_from_slice(extra);
        self.run(&args, env)
    }

    /// The fabricated user settings file (`<userhome>/.qwen/settings.json`).
    fn user_settings(&self) -> PathBuf {
        self.work
            .join("userhome")
            .join(".qwen")
            .join("settings.json")
    }

    /// A fabricated sign-in at `version` whose entry for [`MODEL`] uses `base` (dummy values).
    fn sign_in_at(&self, version: i64, base: &str) {
        let p = self.user_settings();
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(
            &p,
            format!(
                r#"{{"$version":{version},"env":{{"BAILIAN_TOKEN_PLAN_API_KEY":"{FILE_VALUE}"}},"security":{{"auth":{{"selectedType":"openai"}}}},"modelProviders":{{"openai":[{{"id":"{MODEL}","name":"Qwen","baseUrl":"{base}","envKey":"BAILIAN_TOKEN_PLAN_API_KEY"}}]}}}}"#
            ),
        )
        .unwrap();
    }

    fn sign_in(&self) {
        self.sign_in_at(4, BASE_URL);
    }

    fn qwen_home(&self) -> PathBuf {
        self.home.join("c3").join("qwen-home")
    }

    /// A roster file holding `json`.
    fn roster(&self, json: &str) -> String {
        let p = self.work.join("roster.json");
        std::fs::write(&p, json).unwrap();
        p.to_string_lossy().into_owned()
    }

    /// A roster-selected consultation (`--provider <p>`; engine and model come from the entry).
    fn consult_provider(&self, provider: &str, roster: &str, env: &[(&str, &str)]) -> Output {
        let brief = self.brief();
        let mut all: Vec<(&str, &str)> = vec![("CODEX_CONSULT_ROSTER", roster)];
        all.extend_from_slice(env);
        self.run(
            &[
                "consult",
                "--task",
                "t",
                "--provider",
                provider,
                "--purpose",
                "framing",
                "--brief",
                &brief,
                "--prompt",
                "review it",
            ],
            &all,
        )
    }

    fn last_consult(&self) -> Value {
        let s: Value = serde_json::from_str(
            &std::fs::read_to_string(self.repo.join(".collab/t/sessions.json")).unwrap(),
        )
        .unwrap();
        let all = s["codex"]["consults"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        all.last().cloned().unwrap_or(Value::Null)
    }

    fn logs(&self) -> Vec<Value> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn turns(&self) -> Vec<Value> {
        self.logs()
            .into_iter()
            .filter(|l| l["kind"] == "turn")
            .collect()
    }

    /// Every file C3 wrote for task `t` (the ledger, the handoffs) as one text.
    fn records(&self) -> String {
        let mut all = String::new();
        let mut stack = vec![self.repo.join(".collab")];
        while let Some(d) = stack.pop() {
            for x in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = x.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Ok(t) = std::fs::read_to_string(&p) {
                    all.push_str(&t);
                }
            }
        }
        all
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn usable(c: &Value) -> bool {
    c["bridge_outcome"]
        .as_str()
        .unwrap_or("")
        .starts_with("usable")
}

fn names(turn: &Value) -> Vec<String> {
    turn["env"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

// ------------------------------ argv and child environment, both modes

#[test]
fn qwen_argv_and_child_environment_in_both_modes_with_no_key_in_login_mode() {
    let e = setup("argv");
    e.sign_in();

    // the dry run shows the read-only flags
    let o = e.consult("framing", &["--dry-run"], &[]);
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    for f in [
        "-o stream-json",
        "--safe-mode",
        "--approval-mode plan",
        "--core-tools read_file,grep_search,glob,list_directory",
        "--allowed-mcp-server-names none",
        "-m qwen4-max",
    ] {
        assert!(t.contains(f), "{f}: {t}");
    }
    assert!(e.turns().is_empty(), "a dry run started a turn");

    // endpoint mode: C3's provider entry names the key variable, the value only in the environment
    let o = e.consult("framing", &[], &[("FAKE_QWEN_TOOLCALL", "1")]);
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    let c = e.last_consult();
    assert!(usable(&c), "{c}\n{t}");
    let turn = e.turns().pop().expect("an endpoint turn");
    assert_eq!(turn["git_file"], true, "{turn}");
    assert_eq!(turn["mode"], "plan", "{turn}");
    assert_eq!(turn["model"], MODEL, "{turn}");
    assert_eq!(turn["key_name"], KEY_ENV, "{turn}");
    assert_eq!(turn["key_set"], true, "{turn}");
    assert!(turn["stdin_len"].as_i64().unwrap_or(0) > 0, "{turn}");
    let argv: Vec<&str> = turn["argv"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    let sid_at = argv
        .iter()
        .position(|a| *a == "--session-id")
        .expect("--session-id");
    assert_eq!(c["thread"], argv[sid_at + 1], "{c}");
    assert!(!argv.contains(&"--resume"), "{argv:?}");
    let excluded = argv[argv.iter().position(|a| *a == "--exclude-tools").unwrap() + 1];
    for t in [
        "run_shell_command",
        "edit",
        "write_file",
        "web_fetch",
        "agent",
        "skill",
    ] {
        assert!(excluded.split(',').any(|x| x == t), "{t}: {excluded}");
    }
    let s = &turn["settings"];
    let qh = e.qwen_home();
    let qhs = qh.to_string_lossy();
    for k in ["QWEN_HOME", "HOME", "USERPROFILE"] {
        assert_eq!(s[k], qhs.as_ref(), "{k}: {s}");
    }
    assert_eq!(
        s["QWEN_CODE_SYSTEM_SETTINGS_PATH"],
        qh.join("c3-system-settings.json")
            .to_string_lossy()
            .as_ref(),
        "{s}"
    );
    assert_eq!(
        s["QWEN_CODE_SYSTEM_DEFAULTS_PATH"],
        qh.join("c3-system-defaults.json")
            .to_string_lossy()
            .as_ref(),
        "{s}"
    );
    assert_eq!(s["QWEN_CODE_SAFE_MODE"], "true", "{s}");
    assert_eq!(s["QWEN_CODE_LANG"], "en", "{s}");
    assert_eq!(s["C3_CHILD"], "1", "{s}");
    assert_eq!(turn["trusted_folders"], "{}", "{turn}");
    let sys = &turn["system_settings"];
    assert_eq!(sys["$version"], 4, "{sys}");
    assert_eq!(
        sys["modelProviders"]["openai"][0]["envKey"], KEY_ENV,
        "{sys}"
    );
    assert_eq!(
        sys["modelProviders"]["openai"][0]["baseUrl"], BASE_URL,
        "{sys}"
    );
    assert_eq!(sys["security"]["folderTrust"]["enabled"], true, "{sys}");
    assert!(!sys.to_string().contains(KEY_VALUE), "{sys}");
    let n = names(&turn);
    assert!(n.iter().any(|x| x == KEY_ENV), "{n:?}");
    for banned in [
        "BAILIAN_TOKEN_PLAN_API_KEY",
        "DASHSCOPE_API_KEY",
        "OPENAI_API_KEY",
    ] {
        assert!(
            !n.iter().any(|x| x.eq_ignore_ascii_case(banned)),
            "{banned}: {n:?}"
        );
    }

    // login mode: the user's settings as the lowest layer, NO key variable in the child
    let o = e.consult_login(
        "framing",
        &[],
        &[
            ("FAKE_QWEN_TOOLCALL", "1"),
            ("BAILIAN_TOKEN_PLAN_API_KEY", "must-not-reach-the-child"),
        ],
    );
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    assert!(usable(&e.last_consult()), "{}", e.last_consult());
    let turn = e.turns().pop().expect("a login turn");
    let s = &turn["settings"];
    assert_eq!(
        s["QWEN_CODE_SYSTEM_DEFAULTS_PATH"],
        e.user_settings().to_string_lossy().as_ref(),
        "{s}"
    );
    let n = names(&turn);
    for banned in [KEY_ENV, "BAILIAN_TOKEN_PLAN_API_KEY"] {
        assert!(
            !n.iter().any(|x| x.eq_ignore_ascii_case(banned)),
            "{banned}: {n:?}"
        );
    }
    let sys = &turn["system_settings"];
    assert!(sys.get("modelProviders").is_none(), "{sys}");
    assert!(sys["security"].get("auth").is_none(), "{sys}");
    // the fake found the key in the user's own layer (as the CLI does)
    assert_eq!(turn["key_set"], true, "{turn}");
    // no value of the user's file reached a record of C3
    assert!(!e.records().contains(FILE_VALUE));
    assert!(!e.records().contains(KEY_VALUE));
}

// ------------------------------ a new turn and a resume

#[test]
fn qwen_a_new_turn_is_usable_and_a_resume_continues_it() {
    let e = setup("resume");
    let o = e.consult("diff-review", &[], &[("FAKE_QWEN_TOOLCALL", "1")]);
    assert!(o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert!(usable(&c), "{c}");
    let thread = c["thread"].as_str().unwrap_or("").to_string();
    assert_eq!(thread.len(), 36, "{c}");
    assert_eq!(c["usage"]["input_tokens"], 2200, "{c}");
    assert_eq!(c["usage"]["output_tokens"], 40, "{c}");
    assert_eq!(c["usage"]["cached_input_tokens"], 800, "{c}");

    let o2 = e.consult(
        "diff-review",
        &["--mode", "resume", "--thread", &thread],
        &[("FAKE_QWEN_RESUME_TOOLCALL", "1")],
    );
    assert!(o2.status.success(), "{}", text(&o2));
    let c2 = e.last_consult();
    assert!(usable(&c2), "{c2}");
    assert_eq!(c2["thread"], thread.as_str(), "{c2}");
    let r = e.turns().pop().unwrap();
    assert_eq!(r["resume"], thread.as_str(), "{r}");
    assert_eq!(r["session_id"], "", "a resume gets no --session-id: {r}");

    // a session the CLI no longer has (its store lost it, or another directory): the CLI's own
    // refusal on stderr, exit 1 - recorded with the session-not-found text
    std::fs::remove_file(
        e.qwen_home()
            .join("fake-qwen")
            .join(format!("{thread}.json")),
    )
    .unwrap();
    let o3 = e.consult(
        "diff-review",
        &["--mode", "resume", "--thread", &thread],
        &[("FAKE_QWEN_RESUME_TOOLCALL", "1")],
    );
    assert!(!o3.status.success(), "{}", text(&o3));
    let c3 = e.last_consult();
    assert!(
        c3.to_string().contains("No saved session found with ID"),
        "{c3}\n{}",
        text(&o3)
    );
}

// ------------------------------ each failure class

#[test]
fn qwen_each_failure_class_is_read_from_the_result_event() {
    let cases = [
        ("auth", "auth"),
        ("balance", "quota"),
        ("quota", "quota"),
        ("plan", "quota"),
        ("server", "transport"),
        ("connection", "transport"),
    ];
    for (knob, class) in cases {
        // a fresh setup per case: an auth failure records endpoint health that would refuse the
        // next run before launch
        let e = setup(knob);
        let o = e.consult("diff-review", &[], &[("FAKE_QWEN_ERROR", knob)]);
        assert!(!o.status.success(), "{knob}: {}", text(&o));
        let c = e.last_consult();
        assert_eq!(
            c["provider_failure"]["class"],
            class,
            "{knob}: {}\n{c}",
            text(&o)
        );
    }
    // a missing key variable: no init event, an auth failure that names the variable
    let e = setup("nokey");
    let o = e.consult("diff-review", &[], &[(KEY_ENV, "")]);
    assert!(!o.status.success(), "{}", text(&o));
    // (the preflight refuses it before launch, so no ledger entry exists)
    let t = text(&o);
    assert!(
        t.contains(KEY_ENV),
        "the refusal names the key variable: {t}"
    );
    // with the preflight skipped, the CLI's own result (no init event) is an auth failure
    let o = e.consult("diff-review", &["--skip-preflight"], &[(KEY_ENV, "")]);
    assert!(!o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert_eq!(c["provider_failure"]["class"], "auth", "{c}");
    assert!(c.to_string().contains("Missing API key"), "{c}");
    // a login turn's auth failure carries the user's step
    let e = setup("loginauth");
    e.sign_in();
    let o = e.consult_login("diff-review", &[], &[("FAKE_QWEN_ERROR", "auth")]);
    assert!(!o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert_eq!(c["provider_failure"]["class"], "auth", "{c}");
    assert!(c.to_string().contains("/auth"), "{c}");
}

// ------------------------------ the init guard

#[test]
fn qwen_the_init_guard_stops_a_turn_before_its_answer() {
    let cases: [(&str, &str, &str); 5] = [
        (
            "FAKE_QWEN_EXTRA_TOOL",
            "run_shell_command",
            "`run_shell_command`",
        ),
        ("FAKE_QWEN_EXTRA_TOOL", "brand_new_tool", "`brand_new_tool`"),
        ("FAKE_QWEN_MCP", "1", "MCP server"),
        ("FAKE_QWEN_INIT_MODEL", "coder-model", "not the requested"),
        ("FAKE_QWEN_NO_INIT", "1", "before its init event"),
    ];
    for (knob, value, why) in cases {
        let e = setup("guard");
        let o = e.consult(
            "framing",
            &[],
            &[(knob, value), ("FAKE_QWEN_TOOLCALL", "1")],
        );
        let t = text(&o);
        assert!(!o.status.success(), "{knob}={value}: {t}");
        let c = e.last_consult();
        assert!(!usable(&c), "{knob}: {c}");
        let all = format!("{t}\n{c}");
        assert!(all.contains("init guard"), "{knob}: {all}");
        assert!(all.contains(why), "{knob}: {all}");
        assert_eq!(c["provider_failure"]["class"], "capability", "{knob}: {c}");
    }
    // a session other than the one C3 named
    let e = setup("othersid");
    let o = e.consult("framing", &[], &[("FAKE_QWEN_OTHER_SESSION", "1")]);
    assert!(!o.status.success(), "{}", text(&o));
    assert!(
        e.last_consult().to_string().contains("expected, qwen used"),
        "{}",
        e.last_consult()
    );
}

// ------------------------------ a timeout keeps the partial answer

#[test]
fn qwen_a_timeout_keeps_the_partial_answer() {
    let e = setup("timeout");
    let o = e.consult(
        "diff-review",
        &["--timeout-sec", "4", "--continue-sec", "0"],
        &[("FAKE_QWEN_HANG", "1")],
    );
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    let t = text(&o);
    let c = e.last_consult();
    let all = format!("{t}\n{c}");
    assert!(all.contains("timeout"), "{all}");
    let partial = e.repo.join(".collab/t/handoffs/02-qwen-reply.partial.md");
    let body = std::fs::read_to_string(&partial).unwrap_or_default();
    assert!(body.contains("partial review text"), "{body}\n{all}");
    assert_eq!(c["reply_kept"], "partial", "{c}");
}

// ------------------------------ the billing guard

#[test]
fn qwen_the_billing_guard_refuses_per_token_routes() {
    let e = setup("billing");
    // a direct endpoint run takes a plan host only
    let o = e.consult_at(
        "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
        "framing",
        &[],
        &[],
    );
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("api_billing"), "{t}");
    assert!(e.turns().is_empty(), "a turn started: {:?}", e.turns());
    // a roster entry that accepted per-token billing runs
    let rp = e.roster(&format!(
        r#"{{"roster_version":1,"reviewers":[{{"provider":"qwen-api","engine":"qwen","model":"{MODEL}","auth":"endpoint","endpoint":{{"base_url":"https://dashscope-intl.aliyuncs.com/compatible-mode/v1","env_key":"{KEY_ENV}"}},"ext":{{"c3":{{"api_billing":"accepted"}}}}}}]}}"#
    ));
    let o = e.consult_provider("qwen-api", &rp, &[]);
    assert!(o.status.success(), "{}", text(&o));
    // login: an entry on a per-token host is refused before anything starts
    let e = setup("billing-login");
    e.sign_in_at(4, "https://dashscope-intl.aliyuncs.com/compatible-mode/v1");
    let o = e.consult_login("framing", &[], &[]);
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("api_billing"), "{t}");
    assert!(e.turns().is_empty(), "{:?}", e.turns());
    // login: a settings file at another version is refused (the CLI would rewrite it)
    let e = setup("version-login");
    e.sign_in_at(3, BASE_URL);
    let before = std::fs::read(e.user_settings()).unwrap();
    let o = e.consult_login("framing", &[], &[]);
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("\"$version\": 3"), "{t}");
    assert!(e.turns().is_empty(), "{:?}", e.turns());
    assert_eq!(std::fs::read(e.user_settings()).unwrap(), before);
    // login: no settings file at all is an auth failure with the user's step
    let e = setup("nofile-login");
    let o = e.consult_login("framing", &["--skip-preflight"], &[]);
    let t = format!("{}\n{}", text(&o), e.last_consult());
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("/auth"), "{t}");
    assert!(e.turns().is_empty(), "{:?}", e.turns());
}

// ------------------------------ the private home: never adopted, no planted layers

#[test]
fn qwen_the_private_home_is_never_adopted_and_planted_layers_stop_every_start() {
    // a folder at the home's name that C3 did not create (not private): refused, nothing started
    let e = setup("adopt");
    std::fs::create_dir_all(e.qwen_home()).unwrap();
    std::fs::write(e.qwen_home().join("left.txt"), "x").unwrap();
    let o = e.consult("framing", &[], &[("FAKE_QWEN_TOOLCALL", "1")]);
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("not a folder private to this account"), "{t}");
    assert!(
        e.logs().is_empty(),
        "a qwen process started: {:?}",
        e.logs()
    );
    assert!(e.qwen_home().join("left.txt").exists());

    // C3's own home: a planted layer stops the turn and the version probe; nothing is removed
    let e = setup("planted");
    let o = e.consult("framing", &[], &[("FAKE_QWEN_TOOLCALL", "1")]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(c3::state_dir::is_private_dir(&e.qwen_home()).unwrap());
    let first = e.turns().pop().unwrap();
    let entries: Vec<&str> = first["home_entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    for absent in [
        "settings.json",
        ".env",
        ".qwen",
        ".agents",
        "QWEN.md",
        "AGENTS.md",
    ] {
        assert!(!entries.contains(&absent), "{absent}: {entries:?}");
    }
    for name in ["settings.json", ".env", ".qwen"] {
        let p = e.qwen_home().join(name);
        if name == ".qwen" {
            std::fs::create_dir(&p).unwrap();
        } else {
            std::fs::write(&p, "{}").unwrap();
        }
        let before = e.logs().len();
        for extra in [&[][..], &["--skip-preflight"][..]] {
            let o = e.consult("framing", extra, &[("FAKE_QWEN_TOOLCALL", "1")]);
            let t = text(&o);
            assert!(!o.status.success(), "{name} {extra:?}: {t}");
            assert!(t.contains(name), "{name} {extra:?}: {t}");
            assert!(t.contains("configuration layer"), "{name} {extra:?}: {t}");
        }
        assert_eq!(e.logs().len(), before, "{name}: a qwen process started");
        assert!(p.exists(), "{name} was removed");
        let _ = std::fs::remove_dir(&p);
        let _ = std::fs::remove_file(&p);
    }
    let o = e.consult("framing", &[], &[("FAKE_QWEN_TOOLCALL", "1")]);
    assert!(o.status.success(), "{}", text(&o));
}

// ------------------------------ the zero-read guard, a write attempt

#[test]
fn qwen_the_zero_read_guard_and_a_write_attempt() {
    let e = setup("zero");
    let o = e.consult("diff-review", &[], &[]);
    assert!(!o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    let oc = c["bridge_outcome"].as_str().unwrap_or("");
    assert!(oc.contains("without reading any file"), "{c}");
    assert_eq!(c["provider_failure"]["class"], "capability", "{c}");

    let e = setup("write");
    let o = e.consult(
        "diff-review",
        &[],
        &[("FAKE_QWEN_DENIED_WRITE", "1"), ("FAKE_QWEN_TOOLCALL", "1")],
    );
    assert!(o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert!(usable(&c), "{c}");
    assert!(c.to_string().contains("denied 1 tool call"), "{c}");

    let o = e.consult("framing", &[], &[("FAKE_QWEN_WRITE", "rogue.txt")]);
    assert!(!o.status.success(), "{}", text(&o));
}

// ------------------------------ the version probe and the providers row

#[test]
fn qwen_the_version_probe_runs_in_the_engine_environment_and_waits_for_nobody() {
    let e = setup("version");
    e.sign_in();
    let rp = e.roster(&format!(
        r#"{{"roster_version":1,"reviewers":[{{"provider":"qwen","engine":"qwen","model":"{MODEL}","plan":"alibaba"}}]}}"#
    ));
    let o = e.run(&["providers"], &[("CODEX_CONSULT_ROSTER", &rp)]);
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    assert!(
        t.contains("signed in: model qwen4-max on a plan provider"),
        "{t}"
    );
    assert!(!t.contains(FILE_VALUE), "{t}");
    let v = e
        .logs()
        .into_iter()
        .find(|l| l["kind"] == "version")
        .expect("the probe ran");
    let s = &v["settings"];
    assert_eq!(
        s["QWEN_HOME"],
        e.qwen_home().to_string_lossy().as_ref(),
        "{s}"
    );
    assert_eq!(
        s["USERPROFILE"],
        e.qwen_home().to_string_lossy().as_ref(),
        "{s}"
    );
    assert_eq!(s["QWEN_CODE_SAFE_MODE"], "true", "{s}");
    assert_eq!(
        s["QWEN_CODE_SYSTEM_DEFAULTS_PATH"],
        e.qwen_home()
            .join("c3-system-defaults.json")
            .to_string_lossy()
            .as_ref(),
        "the probe never loads the user's layer: {s}"
    );
    let n = names(&v);
    assert!(!n.iter().any(|x| x == KEY_ENV), "{n:?}");

    // a turn holds the home: no process starts beside it
    let held = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(e.qwen_home().join("c3-run.lock"))
        .unwrap();
    held.lock().unwrap();
    let before = e.logs().len();
    let o = e.run(&["providers"], &[("CODEX_CONSULT_ROSTER", &rp)]);
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(
        e.logs().len(),
        before,
        "a qwen process started beside a running turn"
    );
    drop(held);

    // a settings file without the model: missing, with the user's step
    let e2 = setup("version-missing");
    e2.sign_in();
    let rp2 = e2.roster(
        r#"{"roster_version":1,"reviewers":[{"provider":"qwen","engine":"qwen","model":"qwen-other"}]}"#,
    );
    let o = e2.run(&["providers"], &[("CODEX_CONSULT_ROSTER", &rp2)]);
    let t = text(&o);
    assert!(t.contains("defines no model `qwen-other`"), "{t}");
}
