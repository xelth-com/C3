//! End-to-end tests of the `qwen` engine (`crates/c3/src/engines/qwen.rs`) against
//! `tests/fixtures/fake-qwen.{cmd,ps1}`. Never launches the real `qwen` CLI.
//!
//! The cases: argv and child environment in both modes (no key variable in login mode), a new turn
//! and a resume, each failure class, the init guard (a tool, an MCP server, a model fallback, no
//! init event, a second init, a guard stop that kills), a timeout with partial output, the billing
//! guard, the login mode's version gate and the user's settings file held read-only, the private
//! home that is never adopted and its planted layers, a planted profile, the key's value taken out
//! of every record, the zero-read guard, a denied write, a rogue write and the version probe.
//!
//! These are FAKE-CONTRACT tests: they prove C3's reactions to a model of the CLI (its event shapes,
//! error texts and ten tool names), not the CLI's own behaviour. The fake reads only C3's settings
//! layer and the lowest layer, and does not model the CLI's other layers on purpose. What rests on
//! MEASUREMENTS of qwen 0.29.5 instead (offline, 2026-12-09 - `_qwen/HANDOVER.md`, section 2, and
//! the module doc of the engine), and is NOT shown here: that the reviewed folder's
//! `.qwen/settings.json`, `.env`, `.qwen/.env` and a parent folder's `.env` are not read with
//! folder trust on and `{}` trusted folders; that the real profile's `~/.env`, `~/.qwen/.env`,
//! `~/.agents` are not read once HOME/USERPROFILE/QWEN_HOME point at C3's home; that `--core-tools`
//! is ignored under `--safe-mode`; that a `$version` 3 user file is migrated unless held; that the
//! entry's `baseUrl` wins over `OPENAI_BASE_URL` in the user's `env`. The real tool registry is
//! checked per turn by the init guard, never by this suite.
//!
//! The fake is a PowerShell script: on Windows it runs under Windows PowerShell, elsewhere under
//! `pwsh` - a system without it skips the cases (said on stderr).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

#[cfg(windows)]
const FAKE_CMD: &str = include_str!("fixtures/fake-qwen.cmd");
/// The launcher elsewhere: the arguments as one quoted line, as `%*` gives them on Windows.
#[cfg(unix)]
const FAKE_SH: &str = r#"#!/bin/sh
FAKE_QWEN_ARGS=
for a in "$@"; do FAKE_QWEN_ARGS="$FAKE_QWEN_ARGS \"$a\""; done
export FAKE_QWEN_ARGS
exec pwsh -NoProfile -NonInteractive -File "$(dirname "$0")/fake-qwen.ps1"
"#;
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

/// Whether the fake cannot run here (no `pwsh` outside Windows).
fn no_powershell() -> bool {
    if cfg!(windows) {
        return false;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let missing = !std::env::split_paths(&path).any(|d| d.join("pwsh").is_file());
    if missing {
        eprintln!("skipped: the fake qwen needs pwsh on PATH");
    }
    missing
}

/// Write the fake and its launcher into `work`; the launcher.
fn write_fake(work: &Path) -> PathBuf {
    std::fs::write(work.join("fake-qwen.ps1"), FAKE_PS1).unwrap();
    #[cfg(windows)]
    {
        let fake = work.join("fake-qwen.cmd");
        std::fs::write(&fake, FAKE_CMD.replace("\r\n", "\n").replace('\n', "\r\n")).unwrap();
        fake
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let fake = work.join("fake-qwen");
        std::fs::write(&fake, FAKE_SH).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        fake
    }
}

/// PATH without a directory that holds a real `qwen` launcher.
fn safe_path() -> String {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let kept = std::env::split_paths(&path).filter(|d| {
        !d.as_os_str().is_empty()
            && !["qwen", "qwen.exe", "qwen.cmd"]
                .iter()
                .any(|n| d.join(n).exists())
    });
    std::env::join_paths(kept)
        .unwrap()
        .to_string_lossy()
        .into_owned()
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
    let fake = write_fake(&work);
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

    /// Every file C3 may have written, as one text (F03-6): the collab dir (the ledger, the
    /// handoffs, the turn's event files), the WHOLE codex home (C3's qwen home and its settings
    /// layers, sessions, lock and probe files included) and the user's profile - all but the
    /// fabricated user settings file itself, which holds [`FILE_VALUE`] by design.
    fn records(&self) -> String {
        let mut all = String::new();
        let own = self.user_settings();
        let mut stack = vec![
            self.repo.join(".collab"),
            self.home.clone(),
            self.work.join("userhome"),
        ];
        while let Some(d) = stack.pop() {
            for x in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = x.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p != own {
                    if let Ok(b) = std::fs::read(&p) {
                        all.push_str(&String::from_utf8_lossy(&b));
                    }
                }
            }
        }
        all
    }

    /// [`Env::records`] plus the captured output of the runs given.
    fn records_and(&self, outs: &[&Output]) -> String {
        let mut all = self.records();
        for o in outs {
            all.push_str(&text(o));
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
    if no_powershell() {
        return;
    }
    let e = setup("argv");
    e.sign_in();

    // the dry run shows the planned argv (`--core-tools` among it is IGNORED by the CLI under
    // `--safe-mode` - measured; the read-only set rests on `--exclude-tools`, plan mode and the
    // init guard, not on that flag)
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
    if no_powershell() {
        return;
    }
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
    if no_powershell() {
        return;
    }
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
    if no_powershell() {
        return;
    }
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
    if no_powershell() {
        return;
    }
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
    if no_powershell() {
        return;
    }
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
    if no_powershell() {
        return;
    }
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
    for name in [
        "settings.json",
        ".env",
        ".qwen",
        ".agents",
        "QWEN.md",
        "AGENTS.md",
    ] {
        let p = e.qwen_home().join(name);
        if name == ".qwen" || name == ".agents" {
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

// ------------------------------ the zero-read guard, a denied write, a rogue write

#[test]
fn qwen_the_zero_read_guard_refuses_a_review_that_read_nothing() {
    if no_powershell() {
        return;
    }
    let e = setup("zero");
    let o = e.consult("diff-review", &[], &[]);
    assert!(!o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    let oc = c["bridge_outcome"].as_str().unwrap_or("");
    assert!(oc.contains("without reading any file"), "{c}");
    assert_eq!(c["provider_failure"]["class"], "capability", "{c}");
}

/// (F03-5) A write the CLI's permission declined, as the CLI reports it (`tool_result` with
/// `is_error`, "permission was declined" - the shape of the `qwen_denied_write` fixture): the turn
/// goes on, the reply stays usable, the denial is warned and counts as no read; nothing is written.
#[test]
fn qwen_a_denied_write_as_the_cli_reports_it_is_warned_and_writes_nothing() {
    if no_powershell() {
        return;
    }
    let e = setup("denied");
    let o = e.consult(
        "diff-review",
        &[],
        &[("FAKE_QWEN_DENIED_WRITE", "1"), ("FAKE_QWEN_TOOLCALL", "1")],
    );
    assert!(o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert!(usable(&c), "{c}");
    let all = c.to_string();
    assert!(all.contains("denied 1 tool call"), "{c}");
    assert!(all.contains("permission was declined"), "{c}");
    assert!(!e.repo.join("rogue.txt").exists());
}

/// (F03-5) What this case shows: when the reviewed tree CHANGED during the turn (here the fake
/// writes a file by itself, outside any tool - it ignores `--exclude-tools` and plan mode), C3's
/// tree check withholds the reply (class `permission`). It does NOT show that the CLI refuses a
/// write: that is the measured `--exclude-tools`/plan behaviour and the case above.
#[test]
fn qwen_a_tree_changed_during_the_turn_withholds_the_reply() {
    if no_powershell() {
        return;
    }
    let e = setup("rogue");
    let o = e.consult(
        "framing",
        &[],
        &[
            ("FAKE_QWEN_WRITE", "rogue.txt"),
            ("FAKE_QWEN_TOOLCALL", "1"),
        ],
    );
    assert!(!o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert!(!usable(&c), "{c}");
    assert_eq!(c["provider_failure"]["class"], "permission", "{c}");
    assert!(
        c["bridge_outcome"]
            .as_str()
            .unwrap_or("")
            .contains("rogue.txt"),
        "the outcome names the changed file: {c}"
    );
}

// ------------------------------ the key's value never reaches a record (F02-2 / F03-8)

/// A CLI that echoes the endpoint key's value in its error text and on stderr: every record of
/// C3 - the collab dir, the whole codex home, the user's profile - and the captured output hold
/// `<redacted:NAME>` instead.
#[test]
fn qwen_an_echoed_key_value_is_redacted_in_every_record_and_the_output() {
    if no_powershell() {
        return;
    }
    let e = setup("echo");
    let o = e.consult("diff-review", &[], &[("FAKE_QWEN_ERROR", "echo-key")]);
    assert!(!o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert_eq!(c["provider_failure"]["class"], "auth", "{c}");
    let marker = format!("<redacted:{KEY_ENV}>");
    assert!(c.to_string().contains(&marker), "{c}");
    let all = e.records_and(&[&o]);
    assert!(
        !all.contains(KEY_VALUE),
        "the key's value reached a record or the output"
    );
    assert!(all.contains(&marker));
}

// ------------------------------ a planted profile and planted home layers

/// A planted `~/.env` and `~/.qwen/.env` in the USER's profile: the child's
/// HOME, USERPROFILE and QWEN_HOME are C3's own home, so the CLI is pointed away from them (that it
/// then does not read them is a MEASUREMENT, see the module doc); no value of them reaches a record.
#[test]
fn qwen_a_planted_profile_is_not_the_childs_home() {
    if no_powershell() {
        return;
    }
    let e = setup("profile");
    let uh = e.work.join("userhome");
    std::fs::create_dir_all(uh.join(".qwen")).unwrap();
    let planted = "dummy-planted-profile-value";
    std::fs::write(uh.join(".env"), format!("{KEY_ENV}={planted}\n")).unwrap();
    std::fs::write(
        uh.join(".qwen").join(".env"),
        format!("{KEY_ENV}={planted}\n"),
    )
    .unwrap();
    let o = e.consult("framing", &[], &[("FAKE_QWEN_TOOLCALL", "1")]);
    assert!(o.status.success(), "{}", text(&o));
    let turn = e.turns().pop().unwrap();
    let qh = e.qwen_home();
    for k in ["QWEN_HOME", "HOME", "USERPROFILE"] {
        assert_eq!(
            turn["settings"][k],
            qh.to_string_lossy().as_ref(),
            "{k}: {turn}"
        );
    }
    assert!(!text(&o).contains(planted));
    // the planted files are the user's own (they stay); C3 copied nothing of them
    let mut c3_written = String::new();
    for d in [e.repo.join(".collab"), e.home.clone()] {
        let mut stack = vec![d];
        while let Some(d) = stack.pop() {
            for x in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = x.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Ok(b) = std::fs::read(&p) {
                    c3_written.push_str(&String::from_utf8_lossy(&b));
                }
            }
        }
    }
    assert!(!c3_written.contains(planted));
}

// ------------------------------ the init guard: a second init, a stop that kills (F03-1, F03-2)

#[test]
fn qwen_a_second_init_is_checked_like_the_first() {
    if no_powershell() {
        return;
    }
    let e = setup("init2");
    let o = e.consult(
        "framing",
        &[],
        &[("FAKE_QWEN_SECOND_INIT", "1"), ("FAKE_QWEN_TOOLCALL", "1")],
    );
    assert!(!o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert!(!usable(&c), "{c}");
    let oc = c["bridge_outcome"].as_str().unwrap_or("");
    assert!(oc.contains("stopped by C3's init guard"), "{c}");
    assert!(oc.contains("`run_shell_command`"), "{c}");
    assert_eq!(c["provider_failure"]["class"], "capability", "{c}");
    assert!(
        !e.repo
            .join(".collab/t/handoffs/02-qwen-reply.partial.md")
            .exists(),
        "a refused turn keeps no partial"
    );
}

/// A guard stop on a live turn kills the tree and is recorded exactly as a timeout's kill is
/// (`kill_confirmed`), with no partial and no continuation.
#[test]
fn qwen_a_guard_stop_records_its_kill_like_a_timeout_and_keeps_no_partial() {
    if no_powershell() {
        return;
    }
    let e = setup("guardkill");
    let o = e.consult(
        "diff-review",
        &["--timeout-sec", "60"],
        &[
            ("FAKE_QWEN_EXTRA_TOOL", "run_shell_command"),
            ("FAKE_QWEN_HANG", "1"),
        ],
    );
    assert!(!o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    let oc = c["bridge_outcome"].as_str().unwrap_or("");
    assert!(
        oc.starts_with("failed: stopped by C3's init guard: "),
        "{c}"
    );
    assert!(!oc.contains("timeout"), "{c}");
    assert_eq!(c["provider_failure"]["class"], "capability", "{c}");
    assert_eq!(c["kill_confirmed"], true, "the kill is recorded: {c}");
    assert!(c.get("timeout_continue").is_none_or(|v| v.is_null()), "{c}");
    assert!(
        !e.repo
            .join(".collab/t/handoffs/02-qwen-reply.partial.md")
            .exists(),
        "{c}"
    );
    assert!(
        c["wall_seconds"].as_f64().unwrap_or(99.0) < 50.0,
        "stopped at once, not at the timeout: {c}"
    );
}

// ------------------------------ the login mode: version gate, the user's file held (F03-4)

#[test]
fn qwen_login_runs_only_on_a_measured_cli_version() {
    if no_powershell() {
        return;
    }
    let e = setup("loginver");
    e.sign_in();
    let o = e.consult_login(
        "framing",
        &[],
        &[("FAKE_QWEN_VERSION", "0.30.1"), ("FAKE_QWEN_TOOLCALL", "1")],
    );
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("version 0.30.1"), "{t}");
    assert!(t.contains("endpoint mode"), "{t}");
    assert!(e.turns().is_empty(), "a turn started: {:?}", e.turns());
    // the probe ran in C3's home with C3's own lowest layer, never the user's file
    let v = e
        .logs()
        .into_iter()
        .find(|l| l["kind"] == "version")
        .expect("the probe ran");
    assert_eq!(
        v["settings"]["QWEN_CODE_SYSTEM_DEFAULTS_PATH"],
        e.qwen_home()
            .join("c3-system-defaults.json")
            .to_string_lossy()
            .as_ref(),
        "{v}"
    );
    // the endpoint mode is not gated by the version
    let o = e.consult(
        "framing",
        &[],
        &[("FAKE_QWEN_VERSION", "0.30.1"), ("FAKE_QWEN_TOOLCALL", "1")],
    );
    assert!(o.status.success(), "{}", text(&o));
}

/// A CLI that tries to rewrite the user's settings file (here the fake, as a migration would): on
/// Windows the file is held read-only for the turn, so it stays byte for byte and the turn goes on;
/// elsewhere there is no such hold, the change is noticed and the reply withheld.
#[test]
fn qwen_login_a_changed_user_settings_file_never_passes_unnoticed() {
    if no_powershell() {
        return;
    }
    let e = setup("loginhold");
    e.sign_in();
    let before = std::fs::read(e.user_settings()).unwrap();
    let o = e.consult_login(
        "framing",
        &[],
        &[
            ("FAKE_QWEN_TOUCH_DEFAULTS", "1"),
            ("FAKE_QWEN_TOOLCALL", "1"),
        ],
    );
    if cfg!(not(windows)) {
        assert!(!o.status.success(), "{}", text(&o));
        let c = e.last_consult();
        assert_eq!(c["provider_failure"]["class"], "capability", "{c}");
        assert!(c.to_string().contains("changed after C3 checked it"), "{c}");
        assert!(!e.records_and(&[&o]).contains(FILE_VALUE));
        return;
    }
    assert!(o.status.success(), "{}", text(&o));
    assert!(usable(&e.last_consult()), "{}", e.last_consult());
    assert_eq!(
        std::fs::read(e.user_settings()).unwrap(),
        before,
        "the user's settings file changed"
    );
    assert!(!e.records_and(&[&o]).contains(FILE_VALUE));
}

// ------------------------------ the version probe and the providers row

#[test]
fn qwen_the_version_probe_runs_in_the_engine_environment_and_waits_for_nobody() {
    if no_powershell() {
        return;
    }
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

// ------------------------------ the two reviews of 2026-12-27

/// A relative `QWEN_HOME` names one file for C3 and another for the CLI in the reviewed worktree.
#[test]
fn qwen_login_refuses_a_relative_settings_folder() {
    if no_powershell() {
        return;
    }
    let e = setup("relhome");
    e.sign_in();
    let dir = e.repo.join(".qwen");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(e.user_settings(), dir.join("settings.json")).unwrap();
    let env = [("QWEN_HOME", ".qwen"), ("FAKE_QWEN_TOOLCALL", "1")];
    let o = e.consult_login("framing", &["--skip-preflight"], &env);
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("relative path"), "{t}");
    assert!(e.turns().is_empty(), "{t}");
}

/// The settings file is marked before it is judged: a change between the check and the start is
/// noticed, and nothing runs on it.
#[test]
fn qwen_login_a_change_between_the_check_and_the_start_starts_nothing() {
    if no_powershell() {
        return;
    }
    let e = setup("window");
    e.sign_in();
    let own = e.user_settings().to_string_lossy().into_owned();
    let o = e.consult_login(
        "framing",
        &[],
        &[
            ("FAKE_QWEN_VERSION_TOUCH", own.as_str()),
            ("FAKE_QWEN_TOOLCALL", "1"),
        ],
    );
    if cfg!(windows) {
        // the file is held from the check on, so the write fails
        assert!(o.status.success(), "{}", text(&o));
        return;
    }
    let c = e.last_consult();
    assert!(!o.status.success(), "{}", text(&o));
    assert!(c.to_string().contains("changed after C3 checked it"), "{c}");
    assert!(e.turns().is_empty(), "{:?}", e.turns());
}

/// While an endpoint turn runs, its output lies in C3's private home only: a C3 killed now would
/// leave no key in the project. Afterwards it lies nowhere.
#[test]
fn qwen_a_running_turns_output_is_not_in_the_project_before_the_key_is_out() {
    if no_powershell() {
        return;
    }
    let e = setup("echohang");
    let stop = std::sync::atomic::AtomicBool::new(false);
    let holds_key = |dir: PathBuf| {
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for x in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = x.path();
                if p.is_dir() {
                    stack.push(p);
                } else if std::fs::read(&p)
                    .is_ok_and(|b| String::from_utf8_lossy(&b).contains(KEY_VALUE))
                {
                    return true;
                }
            }
        }
        false
    };
    let (o, public, private) = std::thread::scope(|s| {
        let watch = s.spawn(|| {
            let (mut public, mut private) = (false, false);
            while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                public |= holds_key(e.repo.join(".collab"));
                private |= holds_key(e.qwen_home());
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            (public, private)
        });
        let o = e.consult(
            "framing",
            &["--timeout-sec", "8", "--continue-sec", "0"],
            &[("FAKE_QWEN_ECHO_HANG", "1")],
        );
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let (public, private) = watch.join().unwrap();
        (o, public, private)
    });
    assert!(private, "the fake echoed the key: {}", text(&o));
    assert!(
        !public,
        "the key's value lay in the project during the turn"
    );
    let all = e.records_and(&[&o]);
    assert!(!all.contains(KEY_VALUE));
    assert!(all.contains(&format!("partial with <redacted:{KEY_ENV}>")));
}

/// Output that cannot be written without the key's value is a failed turn, never a reply.
#[test]
fn qwen_output_that_cannot_be_redacted_is_withheld() {
    if no_powershell() {
        return;
    }
    let e = setup("nowrite");
    let at = e
        .repo
        .join(".collab/t/handoffs/02-qwen-reply.events.jsonl")
        .to_string_lossy()
        .into_owned();
    let o = e.consult(
        "framing",
        &[],
        &[
            ("FAKE_QWEN_MKDIR", at.as_str()),
            ("FAKE_QWEN_TOOLCALL", "1"),
        ],
    );
    assert!(!o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert!(!usable(&c), "{c}");
    assert!(c.to_string().contains("the reply is withheld"), "{c}");
    assert!(!e.records_and(&[&o]).contains(KEY_VALUE));
}

/// A killed turn whose init event passed the guard is continued on its session; one that showed no
/// init event has no session to continue.
#[test]
fn qwen_a_timeout_is_continued_only_after_a_clean_init() {
    if no_powershell() {
        return;
    }
    let e = setup("continue");
    let args = ["--timeout-sec", "6", "--continue-sec", "60"];
    let o = e.consult("diff-review", &args, &[("FAKE_QWEN_HANG", "1")]);
    let c = e.last_consult();
    assert!(o.status.success(), "{}\n{c}", text(&o));
    assert!(usable(&c), "{c}");
    let turns = e.turns();
    assert_eq!(turns.len(), 2, "{turns:?}");
    assert_eq!(turns[1]["resume"], turns[0]["session_id"], "{turns:?}");

    let e = setup("continuenoinit");
    let o = e.consult("diff-review", &args, &[("FAKE_QWEN_DELAY_MS", "60000")]);
    let c = e.last_consult();
    assert!(!o.status.success(), "{}", text(&o));
    assert!(
        c.to_string()
            .contains("the thread of the killed turn is not known"),
        "{c}"
    );
    assert!(e.turns().iter().all(|t| t["resume"] == ""), "{c}");

    // the init event passed the guard but names another session than the one C3 gave
    let e = setup("continueother");
    let env = [("FAKE_QWEN_HANG", "1"), ("FAKE_QWEN_OTHER_SESSION", "1")];
    let o = e.consult("diff-review", &args, &env);
    let c = e.last_consult();
    assert!(!o.status.success(), "{}", text(&o));
    assert!(
        c.to_string()
            .contains("the thread of the killed turn is not known"),
        "{c}"
    );
    let turns = e.turns();
    assert!(!turns.is_empty(), "{c}");
    assert!(turns.iter().all(|t| t["resume"] == ""), "{turns:?}");
}

/// A continuation without an answer whose stream held the key split over two tool results: its tool
/// calls are salvaged, but not when the live guard refused the stream - then nothing of it is kept.
#[test]
fn qwen_a_refused_continuation_leaves_nothing_to_salvage() {
    if no_powershell() {
        return;
    }
    let args = ["--timeout-sec", "6", "--continue-sec", "60"];
    for (ends, refused) in [("lf", false), ("cr", true)] {
        let e = setup(&format!("splittools{ends}"));
        let env = [
            ("FAKE_QWEN_HANG", "1"),
            ("FAKE_QWEN_RESUME_SPLIT_TOOLS", ends),
        ];
        let o = e.consult("diff-review", &args, &env);
        let c = e.last_consult();
        assert!(!o.status.success(), "{ends}: {}", text(&o));
        assert_eq!(e.turns().len(), 2, "{ends}: {c}");
        assert_eq!(c.to_string().contains("init guard"), refused, "{ends}: {c}");
        assert!(!e.records_and(&[&o]).contains(KEY_VALUE), "{ends}");
        let stream = task_files(&e, "continue.events.jsonl");
        assert!(stream.contains("\"withheld\""), "{ends}: {stream}");
        assert_eq!(stream.lines().count() == 1, refused, "{ends}: {stream}");
        let partial = task_files(&e, ".partial.md");
        assert!(partial.contains("partial review text"), "{ends}: {partial}");
        assert_eq!(
            partial.contains("Tool calls (2)"),
            !refused,
            "{ends}: {partial}"
        );
    }
}

/// A re-ask that is killed records its kill like the other turns.
#[test]
fn qwen_a_killed_re_ask_records_its_kill() {
    if no_powershell() {
        return;
    }
    for (tag, extra) in [("insisttime", ""), ("insistguard", "run_shell_command")] {
        let e = setup(tag);
        // the first turn answers without a tool call; its re-ask hangs, or breaks the guard
        let mut env = vec![("FAKE_QWEN_RESUME_HANG", "1")];
        if !extra.is_empty() {
            env.push(("FAKE_QWEN_RESUME_EXTRA_TOOL", extra));
        }
        let o = e.consult("diff-review", &["--timeout-sec", "8"], &env);
        assert!(!o.status.success(), "{}", text(&o));
        let c = e.last_consult();
        assert_eq!(c["read_insist"]["attempts"], 1, "{tag}: {c}");
        assert_eq!(c["kill_confirmed"], true, "{tag}: {c}");
        let guarded = c.to_string().contains("init guard");
        assert_eq!(guarded, !extra.is_empty(), "{tag}: {c}");
    }
}

/// (0.3.1) `--kick` finds the re-ask's child and stops it: the run ends as stopped by the operator.
#[test]
fn qwen_a_kick_stops_a_re_ask() {
    if no_powershell() {
        return;
    }
    let e = setup("insistkick");
    let before = std::time::Instant::now();
    let o = std::thread::scope(|s| {
        let run = s.spawn(|| {
            let env = [("FAKE_QWEN_RESUME_HANG", "1")];
            e.consult("diff-review", &["--timeout-sec", "300"], &env)
        });
        // the first turn is over when the second one is the running child
        let record = e.repo.join(".collab/t/.consult.pending.json");
        while !run.is_finished()
            && !std::fs::read_to_string(&record).is_ok_and(|r| r.contains("a read-insist re-ask"))
        {
            assert!(before.elapsed().as_secs() < 120, "no re-ask");
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let nn = std::fs::read_to_string(&record)
            .ok()
            .and_then(|r| serde_json::from_str::<Value>(&r).ok())
            .map(|r| r["nn"].as_str().unwrap_or("").to_string())
            .unwrap_or_default();
        let k = e.run(&["consult", "--task", "t", "--kick", "--member", &nn], &[]);
        assert!(k.status.success(), "{}", text(&k));
        run.join().unwrap()
    });
    assert!(!o.status.success(), "{}", text(&o));
    assert!(before.elapsed().as_secs() < 200);
    let c = e.last_consult();
    assert_eq!(c["read_insist"]["attempts"], 1, "{c}");
    assert_eq!(c["provider_failure"]["class"], "operator", "{c}");
    assert!(
        c["bridge_outcome"]
            .as_str()
            .unwrap()
            .contains("stopped by the operator"),
        "{c}"
    );
}

/// `c3 providers` and a dry run name a CLI version the login mode does not run on.
#[test]
fn qwen_login_an_unmeasured_version_is_named_before_a_run() {
    if no_powershell() {
        return;
    }
    let e = setup("vershown");
    e.sign_in();
    let roster = e.roster(&format!(
        r#"{{"roster_version":1,"reviewers":[{{"provider":"qwen","engine":"qwen","model":"{MODEL}"}}]}}"#
    ));
    let env = [
        ("CODEX_CONSULT_ROSTER", roster.as_str()),
        ("FAKE_QWEN_VERSION", "0.30.1"),
    ];
    let o = e.run(&["providers"], &env);
    let t = text(&o);
    assert!(t.contains("version 0.30.1"), "{t}");
    let brief = e.brief();
    let args = [
        "consult",
        "--task",
        "t",
        "--provider",
        "qwen",
        "--purpose",
        "framing",
        "--brief",
        &brief,
        "--prompt",
        "x",
        "--dry-run",
    ];
    let o = e.run(&args, &env);
    let t = text(&o);
    assert!(!o.status.success() && t.contains("version 0.30.1"), "{t}");
    let o = e.run(&args, &env[..1]);
    assert!(o.status.success(), "a measured one passes: {}", text(&o));
}

/// A turn that waits for another one's home ends at the operator's kick.
#[test]
fn qwen_a_kick_ends_the_wait_for_the_home() {
    if no_powershell() {
        return;
    }
    let e = setup("kickwait");
    // a first turn makes the private home
    let o = e.consult("framing", &[], &[("FAKE_QWEN_TOOLCALL", "1")]);
    assert!(o.status.success(), "{}", text(&o));
    let before = e.turns().len();
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(e.qwen_home().join("c3-run.lock"))
        .unwrap();
    lock.lock().unwrap();
    let done = std::sync::atomic::AtomicBool::new(false);
    let start = std::time::Instant::now();
    let o = std::thread::scope(|s| {
        s.spawn(|| {
            // C3 clears a stale kick file when it starts: write it until the run has ended
            while !done.load(std::sync::atomic::Ordering::SeqCst) {
                for nn in ["02", "03", "04"] {
                    let _ = std::fs::write(
                        e.repo.join(format!(".collab/t/.consult.kick-{nn}")),
                        "id=test\n",
                    );
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        });
        let o = e.consult("framing", &["--timeout-sec", "300"], &[]);
        done.store(true, std::sync::atomic::Ordering::SeqCst);
        o
    });
    assert!(!o.status.success(), "{}", text(&o));
    assert!(start.elapsed().as_secs() < 45, "{:?}", start.elapsed());
    let c = e.last_consult();
    assert!(c.to_string().contains("stopped by the operator"), "{c}");
    assert_eq!(e.turns().len(), before);
}

/// The CLI can miss the prompt that waits in its stdin (a 500 ms timer of its own); no model was
/// asked then, and C3 starts it once more - not twice.
#[test]
fn qwen_a_missed_prompt_is_given_once_more() {
    if no_powershell() {
        return;
    }
    for (missed, ok) in [("1", true), ("2", false)] {
        let e = setup(&format!("missed{missed}"));
        let o = e.consult(
            "framing",
            &[],
            &[("FAKE_QWEN_NO_INPUT", missed), ("FAKE_QWEN_TOOLCALL", "1")],
        );
        assert_eq!(o.status.success(), ok, "{missed}: {}", text(&o));
        assert_eq!(e.turns().len(), 2, "{missed}");
        assert_eq!(usable(&e.last_consult()), ok, "{missed}");
    }
}

/// What a killed endpoint turn left in the private home is removed by the next turn of either mode.
#[test]
fn qwen_a_leftover_of_a_killed_turn_is_removed_in_both_modes() {
    if no_powershell() {
        return;
    }
    let e = setup("leftover");
    e.sign_in();
    let env = [("FAKE_QWEN_TOOLCALL", "1")];
    // a first turn makes the private home
    let o = e.consult("framing", &[], &env);
    assert!(o.status.success(), "{}", text(&o));
    let left = e.qwen_home().join("c3-turn-0123.out");
    for login in [true, false] {
        std::fs::write(&left, KEY_VALUE).unwrap();
        let o = if login {
            e.consult_login("framing", &[], &env)
        } else {
            e.consult("framing", &[], &env)
        };
        assert!(o.status.success(), "login {login}: {}", text(&o));
        assert!(!left.exists(), "login {login}");
    }
}

/// An endpoint key too short to be taken out of the output is refused, by the variable's name.
#[test]
fn qwen_a_key_too_short_to_redact_starts_nothing() {
    if no_powershell() {
        return;
    }
    let e = setup("shortkey");
    let o = e.consult("framing", &[], &[(KEY_ENV, "zq7#x")]);
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains(KEY_ENV) && t.contains("shorter than 8"), "{t}");
    assert!(
        !e.records_and(&[&o]).contains("zq7#x"),
        "the value is shown"
    );
    assert!(e.turns().is_empty(), "{:?}", e.turns());
}

/// The files under the task's folder whose name ends with `end`, as one text.
fn task_files(e: &Env, end: &str) -> String {
    let mut all = String::new();
    let mut stack = vec![e.repo.join(".collab")];
    while let Some(d) = stack.pop() {
        for x in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = x.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.to_string_lossy().ends_with(end) {
                all.push_str(&std::fs::read_to_string(&p).unwrap_or_default());
            }
        }
    }
    all
}

/// The key's value split over two parts of the answer: the reply has the marker, the stream is not
/// kept. Behind JSON escapes: the error text has the marker, and so has the stream.
#[test]
fn qwen_a_split_or_escaped_key_is_out_of_the_reply_the_error_and_the_stream() {
    if no_powershell() {
        return;
    }
    let marker = format!("<redacted:{KEY_ENV}>");
    let e = setup("split");
    let env = [("FAKE_QWEN_SPLIT_KEY", "1"), ("FAKE_QWEN_TOOLCALL", "1")];
    let o = e.consult("framing", &["--raw"], &env);
    assert!(o.status.success(), "{}", text(&o));
    let all = e.records_and(&[&o]);
    assert!(!all.contains(KEY_VALUE));
    assert!(all.contains(&format!("The key is {marker} as printed.")));
    let stream = task_files(&e, ".events.jsonl");
    assert!(stream.contains("\"withheld\""), "{stream}");
    assert!(
        !stream.contains(&KEY_VALUE[..KEY_VALUE.len() / 2]),
        "{stream}"
    );

    let e = setup("escaped");
    let env = [
        ("FAKE_QWEN_ERROR", "echo-key"),
        ("FAKE_QWEN_ESCAPE_KEY", "1"),
    ];
    let o = e.consult("diff-review", &[], &env);
    assert!(!o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert_eq!(c["provider_failure"]["class"], "auth", "{c}");
    assert!(c.to_string().contains(&marker), "{c}");
    assert!(!e.records_and(&[&o]).contains(KEY_VALUE));
    let stream = task_files(&e, ".events.jsonl");
    assert!(stream.contains(&marker), "{stream}");
    let decoded: Vec<Value> = stream
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    assert!(!format!("{decoded:?}").contains(KEY_VALUE));
}

/// An answer before the init event is refused although a good init follows; and a session the init
/// event did not name is not continued.
#[test]
fn qwen_the_init_event_decides_what_is_an_answer_and_a_session() {
    if no_powershell() {
        return;
    }
    let e = setup("early");
    let o = e.consult("framing", &[], &[("FAKE_QWEN_EARLY_RESULT", "1")]);
    let c = e.last_consult();
    assert!(!o.status.success() && !usable(&c), "{c}");
    assert!(c.to_string().contains("init guard"), "{c}");

    let e = setup("nosession");
    let args = ["--timeout-sec", "6", "--continue-sec", "60"];
    let env = [("FAKE_QWEN_HANG", "1"), ("FAKE_QWEN_INIT_NO_SESSION", "1")];
    let o = e.consult("diff-review", &args, &env);
    assert!(!o.status.success(), "{}", text(&o));
    let turns = e.turns();
    assert!(!turns.is_empty());
    assert!(turns.iter().all(|t| t["resume"] == ""), "{turns:?}");
}

/// A re-ask whose stderr C3 could not write is withheld, although its stream was written before:
/// no file keeps its answer.
#[cfg(unix)]
#[test]
fn qwen_a_withheld_re_ask_is_not_salvaged() {
    use std::os::unix::fs::PermissionsExt;
    if no_powershell() {
        return;
    }
    let e = setup("withheldinsist");
    let tmp = e.work.join("tmp");
    std::fs::create_dir(&tmp).unwrap();
    let told = "the answer nobody may see";
    std::fs::write(&e.reply, told).unwrap();
    let t = tmp.to_string_lossy().into_owned();
    let o = e.consult(
        "diff-review",
        &[],
        &[
            ("TMPDIR", &t),
            ("FAKE_QWEN_RESUME_LOCK_DIR", &t),
            ("FAKE_QWEN_RESUME_TOOLCALL", "1"),
        ],
    );
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert_eq!(c["read_insist"]["attempts"], 1, "{c}");
    assert!(c.to_string().contains("the reply is withheld"), "{c}");
    // the primary turn's stream has the fake's answer too; the re-ask's has it nowhere
    assert_eq!(task_files(&e, "read-insist-1.events.jsonl"), "");
    assert!(!task_files(&e, ".reply.json").contains(told), "{c}");
    assert!(!task_files(&e, ".md").contains(told), "{c}");
}

/// The handoffs folder renamed while a re-ask runs: its text still reaches the run's reply.
#[cfg(unix)]
#[test]
fn qwen_a_re_asks_partial_survives_a_renamed_folder() {
    if no_powershell() {
        return;
    }
    let e = setup("movedinsist");
    let dir = e.repo.join(".collab/t/handoffs");
    let o = e.consult(
        "diff-review",
        &["--timeout-sec", "8"],
        &[
            ("FAKE_QWEN_RESUME_HANG", "1"),
            ("FAKE_QWEN_RESUME_MOVE_DIR", &dir.to_string_lossy()),
        ],
    );
    assert!(!o.status.success(), "{}", text(&o));
    assert!(
        task_files(&e, ".reply.json").contains("partial review text"),
        "{}",
        text(&o)
    );
}

/// A relative `CODEX_HOME` reaches the CLI as an absolute path; one inside the project is refused.
#[test]
fn qwen_a_relative_codex_home_is_made_absolute_and_never_lies_in_the_project() {
    if no_powershell() {
        return;
    }
    let e = setup("relhome");
    let env = [("CODEX_HOME", "../codexhome"), ("FAKE_QWEN_TOOLCALL", "1")];
    let o = e.consult("framing", &[], &env);
    assert!(o.status.success(), "{}", text(&o));
    for t in e.turns() {
        for name in ["QWEN_HOME", "QWEN_CODE_SYSTEM_SETTINGS_PATH"] {
            let p = PathBuf::from(t["settings"][name].as_str().unwrap());
            assert!(p.is_absolute(), "{name}: {}", p.display());
        }
    }
    let inside = e.repo.join("ch");
    std::fs::create_dir(&inside).unwrap();
    std::fs::copy(e.home.join("config.toml"), inside.join("config.toml")).unwrap();
    let before = e.turns().len();
    let o = e.consult("framing", &[], &[("CODEX_HOME", "ch")]);
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("inside the reviewed project"), "{t}");
    assert_eq!(e.turns().len(), before, "a turn started");
    assert!(
        !inside.join("c3").join("qwen-home").exists(),
        "a probe used the home"
    );
}
