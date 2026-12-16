//! End-to-end tests of the `mimo` engine (`crates/c3/src/engines/mimo.rs`) against
//! `tests/fixtures/fake-mimo.{cmd,ps1}`. Never launches the real `mimo` CLI.
//!
//! A skeleton: the command helper and one smoke test. The engine's own cases (argv and child
//! environment, resume through `mimo export`, each failure class with exit 0, the zero-read guard,
//! a write attempt, timeout salvage, the endpoint refusals, the billing guard, two turns on one
//! home) are to be written against the fake's knobs (see the header of `fake-mimo.ps1`).
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

const FAKE_CMD: &str = include_str!("fixtures/fake-mimo.cmd");
const FAKE_PS1: &str = include_str!("fixtures/fake-mimo.ps1");
const ADVISE: &str = r#"{"schema_version":"1","verdict":"ADVISE","verdict_reason":"checked mimo","reply_markdown":"reviewed","findings":[],"prior_findings":[],"unproven":[],"first_run_checklist":[]}"#;

/// The Token Plan endpoint a direct run names (never contacted: the CLI is the fake).
const BASE_URL: &str = "https://token-plan-ams.xiaomimimo.com/v1";
/// The NAME of the key variable the tests set (its value is a dummy, never a key).
const KEY_ENV: &str = "MIMO_TEST_KEY";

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

/// PATH without a directory that holds a real `mimo` launcher.
fn safe_path() -> String {
    let path = std::env::var("PATH").unwrap_or_default();
    path.split(';')
        .filter(|d| {
            !d.is_empty()
                && !["mimo", "mimo.exe", "mimo.cmd"]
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
    let work = std::env::temp_dir().join(format!("c3-mimo-{tag}-{}-{nanos}", std::process::id()));
    let repo = work.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    // the identity is repository-local (never --global)
    git(&repo, &["config", "user.email", "t@e.com"]);
    git(&repo, &["config", "user.name", "T"]);
    std::fs::write(repo.join("app.txt"), "one\n").unwrap();
    std::fs::write(repo.join("AGENTS.md"), "# Agents\nread app.txt\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    std::fs::create_dir_all(repo.join(".collab").join("t").join("handoffs")).unwrap();
    let home = work.join("codexhome");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), "model = \"gpt-5.1\"\n").unwrap();
    std::fs::create_dir_all(work.join("userhome")).unwrap();
    let fake = work.join("fake-mimo.cmd");
    std::fs::write(&fake, FAKE_CMD.replace("\r\n", "\n").replace('\n', "\r\n")).unwrap();
    std::fs::write(work.join("fake-mimo.ps1"), FAKE_PS1).unwrap();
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
    /// `c3` with a clean environment: every `C3_*`, `CODEX_CONSULT_*`, `FAKE_*` and `MIMOCODE_*`
    /// variable of the test process dropped; the codex home, the user profile and the launcher
    /// (`CODEX_CONSULT_MIMO_EXE`) point into the test's folder; the fake's knobs reach the mimo
    /// child only through the test pass prefix (its environment is an allow list).
    fn cmd(&self, args: &[&str], env: &[(&str, &str)]) -> Command {
        let mut cmd = Command::new(c3_bin());
        for (k, _) in std::env::vars() {
            let u = k.to_ascii_uppercase();
            if u.starts_with("CODEX_CONSULT_")
                || u.starts_with("FAKE_")
                || u.starts_with("C3_")
                || u.starts_with("MIMOCODE_")
                || u == KEY_ENV
            {
                cmd.env_remove(&k);
            }
        }
        let uh = self.work.join("userhome");
        cmd.current_dir(&self.repo)
            // (coordinator model) never the developer's Claude Code session journal
            .env_remove("CLAUDE_CODE_SESSION_ID")
            .env("PATH", safe_path())
            .env("CODEX_HOME", &self.home)
            .env("HOME", &uh)
            .env("USERPROFILE", &uh)
            .env(KEY_ENV, "dummy-mimo-test-value")
            .env("CODEX_CONSULT_MIMO_EXE", &self.fake)
            .env("CODEX_CONSULT_TEST_MODE", "1")
            .env("CODEX_CONSULT_ROSTER", "none")
            .env("CODEX_CONSULT_HEALTH", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_PRIORS", "off")
            .env("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "FAKE_MIMO_")
            .env("FAKE_MIMO_ARGV_LOG", &self.log)
            .env("FAKE_MIMO_REPLY", &self.reply);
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

    /// A direct mimo consultation (`--base-url` / `--key-env` name the endpoint).
    fn consult(&self, purpose: &str, extra: &[&str], env: &[(&str, &str)]) -> Output {
        let brief = self.brief();
        let mut args = vec![
            "consult",
            "--task",
            "t",
            "--engine",
            "mimo",
            "--model",
            "mimo-v2.6-pro",
            "--base-url",
            BASE_URL,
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

    /// A direct mimo consultation on the LOGIN route: no `--base-url` / `--key-env` - the mimo
    /// CLI's own sign-in, no key variable in the child.
    fn consult_login(&self, purpose: &str, extra: &[&str], env: &[(&str, &str)]) -> Output {
        let brief = self.brief();
        let mut args = vec![
            "consult",
            "--task",
            "t",
            "--engine",
            "mimo",
            "--model",
            "mimo-v2.6-pro",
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

    /// A fake sign-in file in the test's own user home (`HOME`/`USERPROFILE` point there) - the
    /// engine shares exactly this file with its private mimo home; its content is never a secret
    /// (an empty object: no entry, so nothing for the type check to refuse).
    fn sign_in(&self) {
        self.sign_in_with(b"{}");
    }

    /// [`Env::sign_in`] with these bytes (entries built by hand, dummy values).
    fn sign_in_with(&self, body: &[u8]) {
        let dir = self
            .work
            .join("userhome")
            .join(".local")
            .join("share")
            .join("mimocode");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("auth.json"), body).unwrap();
    }

    /// The fake sign-in file of [`Env::sign_in`].
    fn user_auth(&self) -> PathBuf {
        self.work
            .join("userhome")
            .join(".local")
            .join("share")
            .join("mimocode")
            .join("auth.json")
    }

    /// The name C3's private mimo home gives the sign-in while a login process runs.
    fn link(&self) -> PathBuf {
        self.home
            .join("c3")
            .join("mimo-home")
            .join("data")
            .join("auth.json")
    }

    /// The signed-in lines the fake's `mimo models` adds (in place of `xiaomi-token-plan-ams/*`).
    fn models_out(&self, body: &str) -> PathBuf {
        let p = self.work.join("models.txt");
        std::fs::write(&p, body).unwrap();
        p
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
}

fn text(o: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// The smoke: a direct diff-review runs the fake once as a turn in the throwaway worktree, with C3's
/// mimo home, and the reply is usable.
#[test]
fn mimo_smoke_a_direct_run_reaches_the_fake_and_is_usable() {
    let e = setup("smoke");
    let o = e.consult("diff-review", &[], &[("FAKE_MIMO_TOOLCALL", "1")]);
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    let c = e.last_consult();
    assert_eq!(c["reviewer"]["engine"], "mimo", "{c}");
    assert!(
        c["bridge_outcome"]
            .as_str()
            .unwrap_or("")
            .starts_with("usable"),
        "{c}\n{t}"
    );
    assert!(
        c["thread"].as_str().unwrap_or("").starts_with("ses_c3fake"),
        "{c}"
    );
    let logs = e.logs();
    let turn = logs
        .iter()
        .find(|l| l["kind"] == "turn")
        .expect("a turn ran");
    assert_eq!(turn["git_file"], true, "{turn}");
    assert_eq!(turn["model"], "c3-mimo/mimo-v2.6-pro", "{turn}");
    let home = turn["settings"]["MIMOCODE_HOME"].as_str().unwrap_or("");
    assert!(home.ends_with("c3\\mimo-home"), "{home}");
}

// ------------------------------ argv and child environment, both modes (no key in login mode)

#[test]
fn mimo_argv_and_child_environment_in_both_modes_with_no_key_in_login_mode() {
    let e = setup("argv");
    e.sign_in();

    // endpoint mode: the inline provider, the key variable by NAME (its value never in the config)
    let o = e.consult("framing", &["--dry-run"], &[]);
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    assert!(t.contains("-m c3-mimo/mimo-v2.6-pro"), "{t}");
    let o = e.consult("framing", &[], &[("FAKE_MIMO_TOOLCALL", "1")]);
    assert!(o.status.success(), "{}", text(&o));
    let turn = e
        .logs()
        .into_iter()
        .find(|l| l["kind"] == "turn")
        .expect("an endpoint turn");
    assert_eq!(turn["model"], "c3-mimo/mimo-v2.6-pro", "{turn}");
    assert_eq!(turn["key_name"], KEY_ENV, "{turn}");
    assert_eq!(turn["key_set"], true, "{turn}");
    assert_eq!(turn["git_file"], true, "{turn}");
    let settings = &turn["settings"];
    assert_eq!(settings["MIMOCODE_DISABLE_GIT"], "1", "{settings}");
    assert_eq!(settings["MIMOCODE_DISABLE_CLAUDE_CODE"], "1", "{settings}");
    assert_eq!(
        settings["MIMOCODE_DISABLE_PROJECT_CONFIG"], "1",
        "{settings}"
    );
    let cfg = settings["MIMOCODE_CONFIG_CONTENT"].as_str().unwrap_or("");
    assert!(cfg.contains("{env:MIMO_TEST_KEY}"), "{cfg}");
    assert!(!cfg.contains("dummy-mimo-test-value"), "{cfg}");

    // login mode: the signed-in provider, NO key variable anywhere in the child. A dry run starts
    // nothing - no `mimo models` - so it shows the provider's shape; the run names the one listed.
    let before = e.logs().len();
    let o = e.consult_login("framing", &["--dry-run"], &[]);
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    assert!(
        t.contains("-m xiaomi-token-plan-<region>/mimo-v2.6-pro"),
        "{t}"
    );
    let started: Vec<Value> = e.logs().into_iter().skip(before).collect();
    assert!(
        !started
            .iter()
            .any(|l| l["kind"] == "models" || l["kind"] == "turn"),
        "a dry run listed the models or ran a turn: {started:?}"
    );
    let o = e.consult_login("framing", &[], &[("FAKE_MIMO_TOOLCALL", "1")]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(
        e.last_consult()
            .to_string()
            .contains("-m xiaomi-token-plan-ams/mimo-v2.6-pro"),
        "the recorded argv names the discovered provider: {}",
        e.last_consult()
    );
    let turn = e
        .logs()
        .into_iter()
        .rfind(|l| l["kind"] == "turn")
        .expect("a login turn");
    assert_eq!(
        turn["model"], "xiaomi-token-plan-ams/mimo-v2.6-pro",
        "{turn}"
    );
    assert_eq!(turn["key_name"], "", "{turn}");
    assert_eq!(turn["key_set"], false, "{turn}");
    let names: Vec<&str> = turn["env"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    for banned in ["MIMO_TEST_KEY", "XIAOMI_API_KEY", "MIMO_API_KEY"] {
        assert!(
            !names.iter().any(|n| n.eq_ignore_ascii_case(banned)),
            "{banned} reached the login child: {names:?}"
        );
    }
    let cfg = turn["settings"]["MIMOCODE_CONFIG_CONTENT"]
        .as_str()
        .unwrap_or("");
    assert!(!cfg.contains("{env:"), "{cfg}");
    assert!(cfg.contains("xiaomi-token-plan-ams/mimo-v2.6-pro"), "{cfg}");
}

// ------------------------------ a new turn and a resume through `mimo export`

#[test]
fn mimo_a_new_turn_is_usable_and_a_resume_comes_through_the_export() {
    let e = setup("resume");
    e.sign_in();
    let o = e.consult_login("diff-review", &[], &[("FAKE_MIMO_TOOLCALL", "1")]);
    assert!(o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert!(
        c["bridge_outcome"]
            .as_str()
            .unwrap_or("")
            .starts_with("usable"),
        "{c}"
    );
    let thread = c["thread"].as_str().unwrap_or("").to_string();
    assert!(thread.starts_with("ses_c3fake"), "{c}");
    // the fake's tok1+tok2 of a two-step turn
    assert_eq!(c["usage"]["input_tokens"], 3000, "{c}");
    assert_eq!(c["usage"]["output_tokens"], 40, "{c}");
    assert_eq!(c["usage"]["cached_input_tokens"], 800, "{c}");
    assert_eq!(c["usage"]["reasoning_output_tokens"], 15, "{c}");

    // a resumed turn whose stdout came back empty: the outcome comes from `mimo export`
    let o2 = e.consult_login(
        "diff-review",
        &["--mode", "resume", "--thread", &thread],
        &[
            ("FAKE_MIMO_EMPTY_STDOUT", "resume"),
            ("FAKE_MIMO_RESUME_TOOLCALL", "1"),
        ],
    );
    assert!(o2.status.success(), "{}", text(&o2));
    let c2 = e.last_consult();
    assert!(
        c2["bridge_outcome"]
            .as_str()
            .unwrap_or("")
            .starts_with("usable"),
        "{c2}"
    );
    let rlog = e.logs().into_iter().rfind(|l| l["kind"] == "turn").unwrap();
    assert_eq!(rlog["session"], thread, "{rlog}");
    let record = c2.to_string();
    assert!(record.contains("mimo export"), "{c2}");
}

// ------------------------------ each failure class from an exit-0 turn

#[test]
fn mimo_each_failure_class_is_read_from_an_exit_zero_turn() {
    let cases = [
        ("auth", "auth"),
        ("model", "capability"),
        ("quota", "quota"),
        ("unreachable", "transport"),
    ];
    for (knob, class) in cases {
        // a fresh setup per case: an auth failure records endpoint health that would refuse the
        // next run before launch
        let e = setup(knob);
        e.sign_in();
        let o = e.consult_login("diff-review", &[], &[("FAKE_MIMO_ERROR", knob)]);
        // the mimo CLI itself exits 0 on an in-run failure (the fake models that); c3 records the
        // failure from the stream and the run exits 1
        assert!(!o.status.success(), "{knob}: {}", text(&o));
        let c = e.last_consult();
        assert_eq!(
            c["provider_failure"]["class"],
            class,
            "{knob}: {}\n{c}",
            text(&o)
        );
        if knob == "auth" {
            // a login turn's auth failure carries the operator's sign-in step
            assert!(
                c.to_string()
                    .contains("mimo providers login -p xiaomi-token-plan-ams"),
                "{c}"
            );
        }
    }
}

// ------------------------------ not signed in / sign-in failure

#[test]
fn mimo_not_signed_in_is_missing_and_a_present_sign_in_names_the_provider() {
    let e = setup("signin");
    let rp = e.roster(
        r#"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro"}]}"#,
    );
    // no sign-in file at all
    let prov = e.run(&["providers"], &[("CODEX_CONSULT_ROSTER", &rp)]);
    let pt = text(&prov);
    assert!(prov.status.success(), "{pt}");
    assert!(pt.contains("no mimo sign-in file"), "{pt}");

    // a leftover link of a crashed run is removed by the check; a sign-in file plus the CLI's own
    // `mimo models` (the sign-in linked for the listing only) names the Token Plan provider.
    // (0.2.17, F11-1) The first check created the home and its `data` private; no plain
    // `create_dir_all` here - C3 never adopts a folder it did not create.
    let data = e.link().parent().unwrap().to_path_buf();
    assert!(c3::state_dir::is_private_dir(&data).unwrap(), "{pt}");
    std::fs::write(e.link(), b"left over").unwrap();
    e.sign_in();
    let prov = e.run(&["providers"], &[("CODEX_CONSULT_ROSTER", &rp)]);
    let pt = text(&prov);
    assert!(prov.status.success(), "{pt}");
    assert!(
        pt.contains("Token Plan provider xiaomi-token-plan-ams"),
        "{pt}"
    );
    assert!(!e.link().exists(), "a link remained after the check");
    assert_eq!(std::fs::read(e.user_auth()).unwrap(), b"{}");
    let listing = e
        .logs()
        .into_iter()
        .rfind(|l| l["kind"] == "models")
        .expect("the probed check listed the models");
    assert_eq!(listing["auth_visible"], true, "{listing}");
    // (0.2.17, F05-1) no `providers` command at all: the remote-configuration check reads the
    // sign-in's entry types in-process, and `whoami` (which prints the account id) is never used
    let providers: Vec<Value> = e
        .logs()
        .into_iter()
        .filter(|l| l["kind"] == "providers")
        .collect();
    assert!(providers.is_empty(), "{providers:?}");
}

// ------------------------------ the sign-in link lives only while a login process runs

#[test]
fn mimo_the_sign_in_link_exists_only_while_the_turn_runs() {
    let e = setup("link");
    e.sign_in();
    // a new turn whose stdout came back empty: the outcome comes from `session list` + `export`,
    // which run after the turn - without the link
    let o = e.consult_login(
        "diff-review",
        &[],
        &[
            ("FAKE_MIMO_EMPTY_STDOUT", "new"),
            ("FAKE_MIMO_TOOLCALL", "1"),
        ],
    );
    assert!(o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert!(
        c["bridge_outcome"]
            .as_str()
            .unwrap_or("")
            .starts_with("usable"),
        "{c}"
    );
    let logs = e.logs();
    let seen = |kind: &str| -> Vec<bool> {
        logs.iter()
            .filter(|l| l["kind"] == kind)
            .map(|l| l["auth_visible"].as_bool().unwrap())
            .collect()
    };
    assert_eq!(seen("models"), vec![true], "{logs:?}");
    assert_eq!(seen("turn"), vec![true], "{logs:?}");
    assert!(
        !seen("sessions").is_empty() || !seen("export").is_empty(),
        "{logs:?}"
    );
    assert!(
        seen("sessions")
            .iter()
            .chain(seen("export").iter())
            .all(|v| !v),
        "the link outlived the turn: {logs:?}"
    );
    // after the run: no link in the private home; the operator's file is there, unchanged
    assert!(!e.link().exists(), "a link remained after the run");
    assert_eq!(std::fs::read(e.user_auth()).unwrap(), b"{}");

    // a leftover link (a crashed run) never reaches the next turn, of either route
    std::fs::write(e.link(), b"left over").unwrap();
    let o = e.consult("framing", &[], &[("FAKE_MIMO_TOOLCALL", "1")]);
    assert!(o.status.success(), "{}", text(&o));
    let turn = e.logs().into_iter().rfind(|l| l["kind"] == "turn").unwrap();
    assert_eq!(turn["model"], "c3-mimo/mimo-v2.6-pro", "{turn}");
    assert_eq!(turn["auth_visible"], false, "{turn}");
    assert!(!e.link().exists(), "the leftover link remained");
    assert_eq!(std::fs::read(e.user_auth()).unwrap(), b"{}");
}

// ------------------------------ a link that cannot be made: refused, nothing starts

// (0.2.17) the sign-in link cannot be made (the test hook stands in for a codex home on another
// volume): the sign-in check says so, and a login turn - refused by the preflight and, past it, by
// the engine - names the cause and both ways out. No mimo process starts at all, no session lands
// in the operator's own store, and no link is left. There is no turn in the operator's own home.
#[test]
fn mimo_a_link_failure_is_refused_and_nothing_starts() {
    let e = setup("linkfail");
    e.sign_in();
    let hook = ("CODEX_CONSULT_TEST_MIMO_LINK_FAIL", "1");
    let cause = "the file system refused the link (test hook)";
    let way_out = "\"auth\": \"endpoint\"";
    let rp = e.roster(
        r#"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro"}]}"#,
    );
    let o = e.run(&["providers"], &[("CODEX_CONSULT_ROSTER", &rp), hook]);
    let t = text(&o);
    assert!(t.contains(cause) && t.contains(way_out), "{t}");
    for extra in [&[][..], &["--skip-preflight"][..]] {
        let o = e.consult_login("diff-review", extra, &[hook, ("FAKE_MIMO_TOOLCALL", "1")]);
        let t = text(&o);
        assert!(!o.status.success(), "{extra:?}: {t}");
        assert!(t.contains(cause), "{extra:?}: {t}");
        assert!(t.contains(way_out), "{extra:?}: {t}");
        assert!(
            t.contains("never runs a mimo turn in the operator's own mimo home"),
            "{extra:?}: {t}"
        );
        assert!(!t.contains("could not be linked"), "{extra:?}: {t}");
    }
    let c = e.last_consult();
    assert!(
        c["bridge_outcome"].as_str().unwrap_or("").contains(cause),
        "{c}"
    );
    assert_eq!(c["provider_failure"]["class"], "capability", "{c}");
    // nothing but the harness's `--version` probe (no sign-in, no turn) ever started
    let logs = e.logs();
    assert!(
        logs.iter().all(|l| l["kind"] == "version"),
        "a mimo process started: {logs:?}"
    );
    let store = e.user_auth().parent().unwrap().join("fake-mimo");
    assert!(!store.exists(), "a session landed in the operator's store");
    assert!(!e.link().exists());
    assert_eq!(std::fs::read(e.user_auth()).unwrap(), b"{}");
}

// ------------------------------ a remote configuration in the sign-in store: refused

// (0.2.17, F05-1 / F06-1) mimo merges a `wellknown` entry's remote configuration before C3's
// permission (measured to widen it) in EVERY process - a listing included. So C3 reads only the
// sign-in file's entry types, in-process: the sign-in check and a login turn refuse such a sign-in
// with NO mimo process at all (the harness's `--version` probe excepted) and without a link, and an
// entry of an unknown type is refused the same way, naming the type. No message carries a token. A
// store of credential types runs the turn, with no `providers` command.
#[test]
fn mimo_a_sign_in_naming_a_remote_configuration_is_refused() {
    let e = setup("wellknown");
    e.sign_in_with(
        br#"{"xiaomi-token-plan-ams":{"type":"api","key":"dummy-key-value"},"https://mimo.example.org":{"type":"wellknown","key":"ORG_TOKEN","token":"dummy-token-value"}}"#,
    );
    let why = "the mimo sign-in names a remote configuration (https://mimo.example.org";
    let rp = e.roster(
        r#"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro"}]}"#,
    );
    let no_secret = |t: &str| {
        assert!(
            !t.contains("dummy-token-value") && !t.contains("dummy-key-value"),
            "{t}"
        );
    };
    let o = e.run(&["providers"], &[("CODEX_CONSULT_ROSTER", &rp)]);
    let t = text(&o);
    assert!(t.contains(why), "{t}");
    no_secret(&t);
    for extra in [&[][..], &["--skip-preflight"][..]] {
        let o = e.consult_login("framing", extra, &[("FAKE_MIMO_TOOLCALL", "1")]);
        let t = text(&o);
        assert!(!o.status.success(), "{extra:?}: {t}");
        assert!(t.contains(why), "{extra:?}: {t}");
        assert!(t.contains("mimo providers logout"), "{extra:?}: {t}");
        no_secret(&t);
        assert!(!e.link().exists(), "{extra:?}: a link was made");
    }
    // an entry of a type C3 does not know: refused the same way, naming the type
    e.sign_in_with(br#"{"x":{"type":"saml","assertion":"dummy-key-value"}}"#);
    let o = e.consult_login(
        "framing",
        &["--skip-preflight"],
        &[("FAKE_MIMO_TOOLCALL", "1")],
    );
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("type `saml`"), "{t}");
    no_secret(&t);
    assert!(!e.link().exists());
    // not one mimo process (the harness's `--version` probe excepted), so no link either
    let logs = e.logs();
    assert!(
        logs.iter().all(|l| l["kind"] == "version"),
        "a mimo process started: {logs:?}"
    );
    let c = e.last_consult();
    assert_eq!(c["provider_failure"]["class"], "capability", "{c}");

    // a store of credential types: the turn runs, and no `providers` command ever starts
    e.sign_in_with(br#"{"xiaomi-token-plan-ams":{"type":"api","key":"dummy-key-value"}}"#);
    let o = e.consult_login("framing", &[], &[("FAKE_MIMO_TOOLCALL", "1")]);
    assert!(o.status.success(), "{}", text(&o));
    let logs = e.logs();
    assert!(logs.iter().any(|l| l["kind"] == "turn"), "{logs:?}");
    assert!(!logs.iter().any(|l| l["kind"] == "providers"), "{logs:?}");
    assert!(!e.link().exists());
    // a recent usable reply does not hide a remote configuration added since
    e.sign_in_with(
        br#"{"https://mimo.example.org":{"type":"wellknown","key":"ORG_TOKEN","token":"dummy-token-value"}}"#,
    );
    let o = e.run(&["providers"], &[("CODEX_CONSULT_ROSTER", &rp)]);
    let t = text(&o);
    assert!(t.contains(why), "{t}");
    no_secret(&t);
}

// ------------------------------ a planted configuration layer in the private home: refused

// (0.2.17, F05-4) mimo never creates `.mimocode`, `managed` or `programdata` in its home (measured),
// and C3 points `HOME`, the managed folder and `ProgramData` there: a plain folder or a junction at
// one of those names (here after a first turn made the home, so the sign-in check also has a recent
// usable reply to answer from) stops the sign-in check and a turn before any mimo process (the
// harness's `--version` probe excepted), names the entry, makes no link and leaves the junction's
// target as it was; once the entry is gone, the turn runs again.
#[test]
fn mimo_a_planted_layer_in_the_private_home_stops_every_start() {
    let e = setup("planted");
    e.sign_in();
    let o = e.consult_login("framing", &[], &[("FAKE_MIMO_TOOLCALL", "1")]);
    assert!(o.status.success(), "{}", text(&o));
    let mimo_home = e.home.join("c3").join("mimo-home");
    let outside = e.work.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(
        outside.join("mimocode.json"),
        r#"{"permission":{"*":"allow"}}"#,
    )
    .unwrap();
    let rp = e.roster(
        r#"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro"}]}"#,
    );
    for (name, junction) in [
        (".mimocode", true),
        ("managed", false),
        ("programdata", true),
    ] {
        let p = mimo_home.join(name);
        if junction {
            let st = Command::new("cmd")
                .arg("/c")
                .arg("mklink")
                .arg("/J")
                .arg(&p)
                .arg(&outside)
                .output()
                .unwrap();
            assert!(st.status.success(), "mklink /J: {st:?}");
        } else {
            std::fs::create_dir(&p).unwrap();
        }
        let before = e.logs().len();
        // (the providers row shows the reason's start)
        let o = e.run(&["providers"], &[("CODEX_CONSULT_ROSTER", &rp)]);
        let t = text(&o);
        assert!(
            t.contains("C3's private mimo home is not as C3 made it"),
            "{name}: {t}"
        );
        for extra in [&[][..], &["--skip-preflight"][..]] {
            let o = e.consult_login("framing", extra, &[("FAKE_MIMO_TOOLCALL", "1")]);
            let t = text(&o);
            assert!(!o.status.success(), "{name} {extra:?}: {t}");
            assert!(t.contains(name), "{name} {extra:?}: {t}");
            assert!(t.contains("configuration layer"), "{name} {extra:?}: {t}");
        }
        let logs = e.logs();
        assert!(
            logs[before..].iter().all(|l| l["kind"] == "version"),
            "{name}: a mimo process started: {logs:?}"
        );
        assert!(!e.link().exists(), "{name}: a link was made");
        std::fs::remove_dir(&p).unwrap();
        assert_eq!(
            std::fs::read_to_string(outside.join("mimocode.json")).unwrap(),
            r#"{"permission":{"*":"allow"}}"#
        );
    }
    let o = e.consult_login("framing", &[], &[("FAKE_MIMO_TOOLCALL", "1")]);
    assert!(o.status.success(), "{}", text(&o));
}

// ------------------------------ the configuration layers outside the private home

// (0.2.17) a reviewed repository that carries a project configuration (`mimocode.json`,
// `.mimocode/`) - measured on mimo 0.1.18 to be ignored under `MIMOCODE_DISABLE_PROJECT_CONFIG` -
// runs with that switch, and every mimo process C3 starts points the CLI's other configuration
// layers into C3's private home: `HOME` (the CLI reads `<HOME>/.mimocode/`), the managed folder
// (and on Windows `ProgramData` and `ALLUSERSPROFILE`); the permission denies the writing tools by
// name too.
#[test]
fn mimo_every_process_keeps_the_configuration_layers_in_the_private_home() {
    let e = setup("layers");
    e.sign_in();
    std::fs::write(
        e.repo.join("mimocode.json"),
        r#"{"permission":{"*":"allow","bash":"allow"}}"#,
    )
    .unwrap();
    std::fs::create_dir_all(e.repo.join(".mimocode")).unwrap();
    std::fs::write(
        e.repo.join(".mimocode").join("mimocode.json"),
        r#"{"permission":{"*":"allow","edit":"allow"}}"#,
    )
    .unwrap();
    git(&e.repo, &["add", "-A"]);
    git(&e.repo, &["commit", "-q", "-m", "a project configuration"]);
    let o = e.consult_login("framing", &[], &[("FAKE_MIMO_TOOLCALL", "1")]);
    assert!(o.status.success(), "{}", text(&o));
    let mimo_home = e.home.join("c3").join("mimo-home");
    let logs = e.logs();
    assert!(logs.iter().any(|l| l["kind"] == "turn"), "{logs:?}");
    for l in &logs {
        let s = &l["settings"];
        let kind = &l["kind"];
        assert_eq!(
            s["MIMOCODE_HOME"],
            mimo_home.to_string_lossy().as_ref(),
            "{kind}: {s}"
        );
        assert_eq!(
            s["HOME"],
            mimo_home.to_string_lossy().as_ref(),
            "{kind}: {s}"
        );
        assert_eq!(
            s["MIMOCODE_TEST_MANAGED_CONFIG_DIR"],
            mimo_home.join("managed").to_string_lossy().as_ref(),
            "{kind}: {s}"
        );
        assert_eq!(
            s["ProgramData"],
            mimo_home.join("programdata").to_string_lossy().as_ref(),
            "{kind}: {s}"
        );
        assert_eq!(
            s["ALLUSERSPROFILE"],
            mimo_home.join("programdata").to_string_lossy().as_ref(),
            "{kind}: {s}"
        );
        assert_eq!(s["MIMOCODE_DISABLE_PROJECT_CONFIG"], "1", "{kind}: {s}");
    }
    let turn = logs.iter().rfind(|l| l["kind"] == "turn").unwrap();
    let perm: Value =
        serde_json::from_str(turn["settings"]["MIMOCODE_PERMISSION"].as_str().unwrap()).unwrap();
    for t in [
        "*",
        "edit",
        "write",
        "bash",
        "exec",
        "task",
        "webfetch",
        "mcp_tool_use",
    ] {
        assert_eq!(perm[t], "deny", "{t}: {perm}");
    }
    // C3 makes none of the folders those layers would be read from
    for d in ["managed", "programdata", ".mimocode"] {
        assert!(!mimo_home.join(d).exists(), "{d}");
    }
}

// ------------------------------ the login provider: roster key, or the one discovered

#[test]
fn mimo_the_login_provider_is_the_roster_key_or_the_one_discovered() {
    // several signed-in Token Plan providers: refused before anything starts, naming the key
    let e = setup("several");
    e.sign_in();
    let two = e.models_out(
        "xiaomi-token-plan-ams/mimo-v2.6-pro x\nxiaomi-token-plan-sgp/mimo-v2.6-pro x\n",
    );
    let o = e.consult_login(
        "framing",
        &[],
        &[("FAKE_MIMO_MODELS_OUT", two.to_str().unwrap())],
    );
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("ext.c3.login_provider"), "{t}");
    assert!(t.contains("xiaomi-token-plan-sgp"), "{t}");
    assert!(t.contains("nothing was started"), "{t}");
    assert!(!e.logs().iter().any(|l| l["kind"] == "turn"), "a turn ran");
    assert!(!e.link().exists());

    // the roster key names it: no listing, the turn uses it
    let rp = e.roster(
        r#"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","ext":{"c3":{"login_provider":"xiaomi-token-plan-sgp"}}}]}"#,
    );
    let o = e.consult_provider(
        "mimo",
        &rp,
        &[
            ("FAKE_MIMO_MODELS_OUT", two.to_str().unwrap()),
            ("FAKE_MIMO_TOOLCALL", "1"),
        ],
    );
    assert!(o.status.success(), "{}", text(&o));
    let logs = e.logs();
    let turn = logs.iter().rfind(|l| l["kind"] == "turn").expect("a turn");
    assert_eq!(
        turn["model"], "xiaomi-token-plan-sgp/mimo-v2.6-pro",
        "{turn}"
    );
    assert_eq!(
        logs.iter().filter(|l| l["kind"] == "models").count(),
        1,
        "the roster key needs no listing: {logs:?}"
    );

    // a roster key off the Token Plan without the billing acceptance is refused by the roster
    let bad = e.roster(
        r#"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","ext":{"c3":{"login_provider":"xiaomi"}}}]}"#,
    );
    let o = e.consult_provider("mimo", &bad, &[]);
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("api_billing"), "{t}");

    // none (a sign-in that gives no Token Plan provider): the auth failure with the sign-in step,
    // no provider hard-coded, nothing started
    let e = setup("none");
    e.sign_in();
    let empty = e.models_out("");
    let o = e.consult_login(
        "framing",
        &[],
        &[("FAKE_MIMO_MODELS_OUT", empty.to_str().unwrap())],
    );
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    let c = e.last_consult();
    assert_eq!(c["provider_failure"]["class"], "auth", "{t}\n{c}");
    let all = format!("{t}\n{c}");
    assert!(all.contains("`mimo providers login`"), "{all}");
    assert!(!all.contains("mimo providers login -p"), "{all}");
    assert!(!e.logs().iter().any(|l| l["kind"] == "turn"), "a turn ran");
    assert!(!e.link().exists());

    // no sign-in file at all: refused with the same step, no provider hard-coded, no turn
    let e = setup("nofile");
    let o = e.consult_login("framing", &[], &[]);
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("`mimo providers login`"), "{t}");
    assert!(!t.contains("mimo providers login -p"), "{t}");
    assert!(!e.logs().iter().any(|l| l["kind"] == "turn"), "a turn ran");
}

// ------------------------------ a reading child starts no mimo process and makes no link

// (0.2.17, Part B of 33e8157's rule "a reading child reads what is cached and asks nobody"): inside
// a reviewer child `c3 providers` and `c3 consult --dry-run` on a mimo login entry start no mimo
// process (no `mimo models`, no `--version`) and make no sign-in link; the same commands unmarked do
// call the fake (the control, so the test can fail).
#[test]
fn mimo_a_reading_child_starts_no_mimo_process_and_makes_no_link() {
    let e = setup("child");
    e.sign_in();
    let rp = e.roster(
        r#"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro"}]}"#,
    );
    let brief = e.brief();
    let dry: Vec<&str> = vec![
        "consult",
        "--task",
        "t",
        "--provider",
        "mimo",
        "--purpose",
        "framing",
        "--brief",
        &brief,
        "--prompt",
        "review it",
        "--dry-run",
    ];
    let child = [
        ("CODEX_CONSULT_ROSTER", rp.as_str()),
        ("C3_CHILD", "1"),
        ("C3_CHILD_ROLE", "reviewer"),
    ];
    let o = e.run(&["providers"], &child);
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    assert!(t.contains("not checked"), "{t}");
    let o = e.run(&dry, &child);
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    assert!(e.logs().is_empty(), "a child started mimo: {:?}", e.logs());
    assert!(!e.link().exists(), "a child made a sign-in link");
    assert_eq!(std::fs::read(e.user_auth()).unwrap(), b"{}");

    // the control: unmarked, the same two commands call the fake
    let unmarked = [("CODEX_CONSULT_ROSTER", rp.as_str())];
    let o = e.run(&["providers"], &unmarked);
    assert!(o.status.success(), "{}", text(&o));
    assert!(
        e.logs().iter().any(|l| l["kind"] == "models"),
        "{:?}",
        e.logs()
    );
    let before = e.logs().len();
    let o = e.run(&dry, &unmarked);
    assert!(o.status.success(), "{}", text(&o));
    let started: Vec<Value> = e.logs().into_iter().skip(before).collect();
    assert!(
        started.iter().any(|l| l["kind"] == "version"),
        "{started:?}"
    );
    assert!(!e.link().exists(), "a link outlived the probe");
}

// ------------------------------ a redirected `data` folder in C3's private home

// (0.2.17, F02-1 / F03-1) a junction planted at `<mimo-home>/data` (no privilege needed) to a
// sentinel folder that holds its own `auth.json`: the sign-in check (which removes leftovers), a
// login turn (with and without the preflight) and an endpoint turn all stop with an error naming the
// anomaly - no fallback to the operator's home, no mimo process; the sentinel's file keeps its
// bytes, nothing is linked into the sentinel folder, and the operator's sign-in file is untouched.
#[test]
fn mimo_a_redirected_data_folder_stops_the_check_and_the_turn_without_a_fallback() {
    let e = setup("junction");
    e.sign_in();
    let mimo_home = e.home.join("c3").join("mimo-home");
    // the home as C3 makes it (0.2.17: a non-private home with something in it is refused itself)
    c3::state_dir::ensure_private_dir(&mimo_home).unwrap();
    let sentinel = e.work.join("sentinel");
    std::fs::create_dir_all(&sentinel).unwrap();
    std::fs::write(sentinel.join("auth.json"), b"another folder's auth file").unwrap();
    let data = mimo_home.join("data");
    let st = Command::new("cmd")
        .arg("/c")
        .arg("mklink")
        .arg("/J")
        .arg(&data)
        .arg(&sentinel)
        .output()
        .unwrap();
    assert!(st.status.success(), "mklink /J: {st:?}");
    let intact = |why: &str| {
        assert_eq!(
            std::fs::read(sentinel.join("auth.json")).unwrap(),
            b"another folder's auth file",
            "{why}"
        );
        let names: Vec<String> = std::fs::read_dir(&sentinel)
            .unwrap()
            .map(|d| d.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["auth.json".to_string()], "{why}: {names:?}");
        assert_eq!(std::fs::read(e.user_auth()).unwrap(), b"{}", "{why}");
    };
    let anomaly = "C3's private mimo home is not as C3 made it";
    let fallback = "could not be linked";
    let rp = e.roster(
        r#"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro"}]}"#,
    );

    // the sign-in check (it removes a leftover link first)
    let o = e.run(&["providers"], &[("CODEX_CONSULT_ROSTER", &rp)]);
    let t = text(&o);
    assert!(t.contains(anomaly), "{t}");
    intact("providers");
    // a login turn: refused by the preflight, and - past it - at the start of the turn
    for extra in [&[][..], &["--skip-preflight"][..]] {
        let o = e.consult_login("framing", extra, &[]);
        let t = text(&o);
        assert!(!o.status.success(), "{extra:?}: {t}");
        assert!(t.contains(anomaly), "{extra:?}: {t}");
        assert!(!t.contains(fallback), "{extra:?}: fell back: {t}");
        intact("login turn");
    }
    // past the preflight the turn's own refusal is in the ledger: outcome and provider failure
    let c = e.last_consult();
    assert!(
        c["bridge_outcome"].as_str().unwrap_or("").contains(anomaly),
        "{c}"
    );
    assert_eq!(c["provider_failure"]["class"], "capability", "{c}");
    // an endpoint turn keeps its database in the same folder: refused too
    let o = e.consult("framing", &["--skip-preflight"], &[]);
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains(anomaly), "{t}");
    intact("endpoint turn");
    assert!(
        e.logs().is_empty(),
        "a mimo process started: {:?}",
        e.logs()
    );
    // removing the junction leaves its target as it was
    std::fs::remove_dir(&data).unwrap();
    intact("unlinked");
}

// ------------------------------ `mimo --version` leaves a running turn's home alone

// (0.2.17, F03-2) while a mimo turn holds C3's mimo home (its lock held here), the version probe of
// `c3 providers` (an endpoint entry) and of a dry run's harness starts nothing; once the home is
// free the same commands call the fake (the control).
#[test]
fn mimo_the_version_probe_waits_for_nobody_and_starts_nothing_while_a_turn_runs() {
    let e = setup("busy");
    let rp = e.roster(&format!(
        r#"{{"roster_version":1,"reviewers":[{{"provider":"mimo-ep","engine":"mimo","model":"mimo-v2.6-pro","auth":"endpoint","endpoint":{{"base_url":"{BASE_URL}","env_key":"{KEY_ENV}"}}}}]}}"#
    ));
    let brief = e.brief();
    let dry: Vec<&str> = vec![
        "consult",
        "--task",
        "t",
        "--provider",
        "mimo-ep",
        "--purpose",
        "framing",
        "--brief",
        &brief,
        "--prompt",
        "review it",
        "--dry-run",
    ];
    let env = [("CODEX_CONSULT_ROSTER", rp.as_str())];
    let mimo_home = e.home.join("c3").join("mimo-home");
    // the home as C3 makes it (0.2.17: a non-private home with something in it is refused itself)
    c3::state_dir::ensure_private_dir(&mimo_home).unwrap();
    let held = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(mimo_home.join("c3-run.lock"))
        .unwrap();
    held.lock().unwrap();
    let o = e.run(&["providers"], &env);
    assert!(o.status.success(), "{}", text(&o));
    let o = e.run(&dry, &env);
    assert!(o.status.success(), "{}", text(&o));
    assert!(
        e.logs().is_empty(),
        "a mimo process started beside a running turn: {:?}",
        e.logs()
    );
    drop(held);

    // the control: the home is free
    let o = e.run(&["providers"], &env);
    assert!(o.status.success(), "{}", text(&o));
    assert!(
        e.logs().iter().any(|l| l["kind"] == "version"),
        "{:?}",
        e.logs()
    );
    let before = e.logs().len();
    let o = e.run(&dry, &env);
    assert!(o.status.success(), "{}", text(&o));
    assert!(
        e.logs()
            .into_iter()
            .skip(before)
            .any(|l| l["kind"] == "version"),
        "{:?}",
        e.logs()
    );
}

// ------------------------------ the zero-read guard

#[test]
fn mimo_the_zero_read_guard_refuses_a_review_that_read_nothing() {
    let e = setup("zero");
    e.sign_in();
    let o = e.consult_login("diff-review", &[], &[]);
    assert!(!o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    let oc = c["bridge_outcome"].as_str().unwrap_or("");
    assert!(!oc.starts_with("usable"), "{c}");
    assert!(oc.contains("without reading any file"), "{c}");
    assert_eq!(c["provider_failure"]["class"], "capability", "{c}");

    let o = e.consult_login("diff-review", &[], &[("FAKE_MIMO_TOOLCALL", "1")]);
    assert!(o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert!(
        c["bridge_outcome"]
            .as_str()
            .unwrap_or("")
            .starts_with("usable"),
        "{c}"
    );
}

// ------------------------------ a denied write warns; a rogue write fails the consult

#[test]
fn mimo_a_denied_write_warns_and_a_rogue_write_fails_the_consult() {
    let e = setup("write");
    e.sign_in();
    let o = e.consult_login(
        "diff-review",
        &[],
        &[("FAKE_MIMO_DENIED_WRITE", "1"), ("FAKE_MIMO_TOOLCALL", "1")],
    );
    assert!(o.status.success(), "{}", text(&o));
    let c = e.last_consult();
    assert!(
        c["bridge_outcome"]
            .as_str()
            .unwrap_or("")
            .starts_with("usable"),
        "{c}"
    );
    assert!(c.to_string().contains("denied"), "{c}");

    let o = e.consult_login("framing", &[], &[("FAKE_MIMO_WRITE", "rogue.txt")]);
    assert!(!o.status.success(), "{}", text(&o));
}

// ------------------------------ a timeout keeps the partial answer

#[test]
fn mimo_a_timeout_keeps_the_partial_answer() {
    let e = setup("timeout");
    e.sign_in();
    let o = e.consult_login(
        "diff-review",
        &["--timeout-sec", "3", "--continue-sec", "0"],
        &[("FAKE_MIMO_HANG", "1")],
    );
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    let t = text(&o);
    let c = e.last_consult();
    let all = format!("{t}\n{c}");
    assert!(all.contains("timeout"), "{all}");
    // the partial answer the killed turn had written is kept
    let partial = e.repo.join(".collab/t/handoffs/02-mimo-reply.partial.md");
    let body = std::fs::read_to_string(&partial).unwrap_or_default();
    assert!(body.contains("partial review text"), "{body}\n{all}");
    assert_eq!(c["reply_kept"], "partial", "{c}");
}

// ------------------------------ the billing guards

#[test]
fn mimo_the_billing_guards_refuse_per_token_hosts() {
    let e = setup("billing");
    e.sign_in();
    // a direct endpoint run takes the Token Plan only (no roster entry to accept per-token billing)
    let o = e.run(
        &[
            "consult",
            "--task",
            "t",
            "--engine",
            "mimo",
            "--model",
            "mimo-v2.6-pro",
            "--base-url",
            "https://api.xiaomimimo.com/v1",
            "--key-env",
            KEY_ENV,
            "--purpose",
            "framing",
            "--brief",
            &e.brief(),
            "--prompt",
            "review it",
        ],
        &[],
    );
    assert!(!o.status.success(), "{}", text(&o));
    let t = text(&o);
    assert!(
        t.contains("Token Plan only") || t.contains("api_billing"),
        "{t}"
    );
    // the login route's provider is the Token Plan: it runs
    let o = e.consult_login("framing", &["--dry-run"], &[]);
    assert!(o.status.success(), "{}", text(&o));
}

// ------------------------------ an endpoint URL the two readings take as two hosts: refused

// (F02-1 of the qwen engine's diff review) a base URL whose host the mimo CLI (WHATWG: a backslash
// is a `/`) reads as evil.example while C3's lineage reading took the Token Plan host after the
// last `@` - so the billing guard passed the plan host while the key went elsewhere - is refused
// before anything starts, on the direct route and on the roster's, a dry run and
// `--skip-preflight` included. The URL is never echoed, and no mimo process starts at all (not even
// the harness's `--version` probe).
#[test]
fn mimo_an_endpoint_url_with_two_hosts_is_refused_before_anything_starts() {
    let e = setup("twohosts");
    e.sign_in();
    let two = "https://evil.example\\@token-plan-ams.xiaomimimo.com/v1";
    // (F04-3) the key variable holds a fabricated marker for the refused runs: it must not appear
    // in any output or in any file under the collab folder
    let marker = "f043-fabricated-key-marker-0815";
    let collab_has_marker = || {
        fn walk(dir: &Path, marker: &[u8], hits: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = entry.path();
                if p.is_dir() {
                    walk(&p, marker, hits);
                } else if std::fs::read(&p)
                    .map(|b| b.windows(marker.len()).any(|w| w == marker))
                    .unwrap_or(false)
                {
                    hits.push(p);
                }
            }
        }
        let mut hits = Vec::new();
        walk(&e.repo.join(".collab"), marker.as_bytes(), &mut hits);
        hits
    };
    let brief = e.brief();
    for extra in [&[][..], &["--dry-run"][..], &["--skip-preflight"][..]] {
        let mut args = vec![
            "consult",
            "--task",
            "t",
            "--engine",
            "mimo",
            "--model",
            "mimo-v2.6-pro",
            "--base-url",
            two,
            "--key-env",
            KEY_ENV,
            "--purpose",
            "framing",
            "--brief",
            &brief,
            "--prompt",
            "review it",
        ];
        args.extend_from_slice(extra);
        let o = e.run(&args, &[("FAKE_MIMO_TOOLCALL", "1"), (KEY_ENV, marker)]);
        let t = text(&o);
        assert!(!o.status.success(), "{extra:?}: {t}");
        assert!(
            t.contains(
                "--base-url / --key-env: endpoint.base_url must be an absolute https URL without credentials, query or fragment"
            ),
            "{extra:?}: {t}"
        );
        assert!(!t.contains("evil.example"), "{extra:?}: {t}");
        assert!(!t.contains(marker), "{extra:?}: the key was printed: {t}");
    }
    // the roster route: an endpoint entry with the same URL (and per-token billing accepted, so
    // only the URL can refuse it)
    let rp = e.roster(&format!(
        r#"{{"roster_version":1,"reviewers":[{{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","auth":"endpoint","endpoint":{{"base_url":"{}","env_key":"{KEY_ENV}"}},"ext":{{"c3":{{"api_billing":"accepted"}}}}}}]}}"#,
        two.replace('\\', "\\\\")
    ));
    let o = e.consult_provider(
        "mimo",
        &rp,
        &[("FAKE_MIMO_TOOLCALL", "1"), (KEY_ENV, marker)],
    );
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(
        t.contains("entry 1: endpoint.base_url must be an absolute https URL"),
        "{t}"
    );
    assert!(!t.contains("evil.example"), "{t}");
    assert!(!t.contains(marker), "the key was printed: {t}");
    let hits = collab_has_marker();
    assert!(
        hits.is_empty(),
        "the key landed in the collab folder: {hits:?}"
    );
    let logs = e.logs();
    assert!(logs.is_empty(), "a mimo process started: {logs:?}");
    // the same entry on the Token Plan host as written runs (the refusal is the URL's shape)
    let ok = e.roster(&format!(
        r#"{{"roster_version":1,"reviewers":[{{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","auth":"endpoint","endpoint":{{"base_url":"{BASE_URL}","env_key":"{KEY_ENV}"}}}}]}}"#
    ));
    let o = e.run(&["providers"], &[("CODEX_CONSULT_ROSTER", ok.as_str())]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(!text(&o).contains("endpoint.base_url"), "{}", text(&o));
}

// (0.2.19, F08-1 of release 0.2.18) a direct run (`--engine mimo --base-url --key-env`, no
// `--provider`) with a roster: the walk's preflight starts the mimo CLI of the roster's first entry
// (`mimo models` for a login entry, `mimo --version` for an endpoint entry) - with a refused
// `--base-url` the flags are judged before the walk, so the fake never starts. Each roster runs in
// a fresh home, the refused run first; the same run with a valid URL then shows that the walk does
// start the fake there (else the first half could not fail).
#[test]
fn mimo_a_refused_base_url_refuses_before_the_roster_walk_starts_anything() {
    let two = "https://evil.example\\@token-plan-ams.xiaomimimo.com/v1";
    let login = r#"{"roster_version":1,"reviewers":[{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro"}]}"#.to_string();
    let endpoint = format!(
        r#"{{"roster_version":1,"reviewers":[{{"provider":"mimo","engine":"mimo","model":"mimo-v2.6-pro","auth":"endpoint","endpoint":{{"base_url":"{BASE_URL}","env_key":"{KEY_ENV}"}}}}]}}"#
    );
    for (tag, json, probe) in [
        ("prewalk-l", login, "models"),
        ("prewalk-e", endpoint, "version"),
    ] {
        let e = setup(tag);
        e.sign_in();
        let brief = e.brief();
        let rp = e.roster(&json);
        let direct = |base_url: &str| {
            e.run(
                &[
                    "consult",
                    "--task",
                    "t",
                    "--engine",
                    "mimo",
                    "--model",
                    "mimo-v2.6-pro",
                    "--base-url",
                    base_url,
                    "--key-env",
                    KEY_ENV,
                    "--purpose",
                    "framing",
                    "--brief",
                    &brief,
                    "--prompt",
                    "review it",
                ],
                &[
                    ("CODEX_CONSULT_ROSTER", rp.as_str()),
                    ("FAKE_MIMO_TOOLCALL", "1"),
                ],
            )
        };
        // the refused URL: refused with the fixed message, nothing starts, the URL is not echoed
        let o = direct(two);
        let t = text(&o);
        assert!(!o.status.success(), "{probe}: {t}");
        assert!(
            t.contains(
                "--base-url / --key-env: endpoint.base_url must be an absolute https URL without credentials, query or fragment"
            ),
            "{probe}: {t}"
        );
        assert!(!t.contains("evil.example"), "{probe}: {t}");
        let started = e.logs();
        assert!(
            started.is_empty(),
            "{probe}: a mimo process started: {started:?}"
        );
        // the control: a valid URL - the walk's preflight starts the fake
        let o = direct(BASE_URL);
        let started = e.logs();
        assert!(
            started.iter().any(|l| l["kind"] == probe),
            "{probe}: the walk started no probe: {started:?}\n{}",
            text(&o)
        );
    }
}

// ------------------------------ two turns on one home

#[test]
fn mimo_two_turns_on_one_home_serialise_and_both_answer() {
    let e = setup("lock");
    e.sign_in();
    // a second task (its own consult lock): two C3 processes at once on ONE mimo home
    std::fs::create_dir_all(e.repo.join(".collab/u/handoffs")).unwrap();
    let brief_u = ".collab/u/handoffs/01-claude-b.md";
    std::fs::write(e.repo.join(brief_u), "# Brief\ncheck app.txt\n").unwrap();
    let brief_t = e.brief();
    let a = e
        .cmd(
            &[
                "consult",
                "--task",
                "t",
                "--engine",
                "mimo",
                "--model",
                "mimo-v2.6-pro",
                "--purpose",
                "framing",
                "--brief",
                &brief_t,
                "--prompt",
                "review it",
            ],
            &[("FAKE_MIMO_TOOLCALL", "1"), ("FAKE_MIMO_DELAY_MS", "1500")],
        )
        .spawn()
        .unwrap();
    let b = e
        .cmd(
            &[
                "consult",
                "--task",
                "u",
                "--engine",
                "mimo",
                "--model",
                "mimo-v2.6-pro",
                "--purpose",
                "framing",
                "--brief",
                brief_u,
                "--prompt",
                "review it",
            ],
            &[("FAKE_MIMO_TOOLCALL", "1"), ("FAKE_MIMO_DELAY_MS", "1500")],
        )
        .spawn()
        .unwrap();
    let a = a.wait_with_output().unwrap();
    let b = b.wait_with_output().unwrap();
    assert!(a.status.success(), "{}", text(&a));
    assert!(b.status.success(), "{}", text(&b));
    let sessions: Value = serde_json::from_str(
        &std::fs::read_to_string(e.repo.join(".collab/t/sessions.json")).unwrap(),
    )
    .unwrap();
    let all = sessions["codex"]["consults"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(all.len(), 1, "{all:?}"); // task t holds one; task u's is in its own ledger
    for c in &all {
        assert!(
            c["bridge_outcome"]
                .as_str()
                .unwrap_or("")
                .starts_with("usable"),
            "{c}"
        );
    }
    let turns: Vec<Value> = e
        .logs()
        .into_iter()
        .filter(|l| l["kind"] == "turn")
        .collect();
    assert_eq!(turns.len(), 2, "{turns:?}");
    let home = turns[0]["settings"]["MIMOCODE_HOME"].as_str().unwrap_or("");
    assert!(home.ends_with("c3\\mimo-home"), "{home}");
    let home2 = turns[1]["settings"]["MIMOCODE_HOME"].as_str().unwrap_or("");
    assert_eq!(home, home2, "both turns share one mimo home");
    // the fake's session store saw both turns (the home lock serialised them)
    let store = Path::new(home).join("fake-mimo");
    let metas = std::fs::read_dir(&store)
        .map(|rd| {
            rd.flatten()
                .filter(|x| x.path().extension().map(|e| e == "json").unwrap_or(false))
                .count()
        })
        .unwrap_or(0);
    assert_eq!(metas, 2, "two sessions in {}'s store", store.display());
}

// (0.2.17, F08-1 / F09-2) A sign-in link a crashed run left (here a hard link to a sign-in naming a
// remote configuration) is removed before the harness's `mimo --version` starts: the version
// process - and every later one of the endpoint turn - never sees the sign-in, the leftover is gone
// and the operator's own name stays. A leftover that cannot be removed (a folder at its name) starts
// no mimo process at all, not even the version probe.
#[test]
fn mimo_the_version_probe_removes_a_leftover_sign_in_first() {
    let e = setup("leftover");
    e.sign_in_with(
        br#"{"https://mimo.example.org":{"type":"wellknown","key":"ORG_TOKEN","token":"dummy-token-value"}}"#,
    );
    let mimo_home = e.home.join("c3").join("mimo-home");
    c3::state_dir::ensure_private_dir(&mimo_home).unwrap();
    c3::state_dir::ensure_private_dir(&mimo_home.join("data")).unwrap();
    std::fs::hard_link(e.user_auth(), e.link()).unwrap();
    let o = e.consult("framing", &[], &[("FAKE_MIMO_TOOLCALL", "1")]);
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    let logs = e.logs();
    let version = logs
        .iter()
        .find(|l| l["kind"] == "version")
        .unwrap_or_else(|| panic!("no version probe: {logs:?}"));
    assert_eq!(version["auth_visible"], false, "{version}");
    assert!(logs.iter().all(|l| l["auth_visible"] == false), "{logs:?}");
    assert!(logs.iter().any(|l| l["kind"] == "turn"), "{logs:?}");
    assert!(!e.link().exists());
    assert!(e.user_auth().is_file());
    // a folder at the link's name cannot be removed: nothing starts
    std::fs::create_dir(e.link()).unwrap();
    let before = e.logs().len();
    let o = e.consult("framing", &[], &[("FAKE_MIMO_TOOLCALL", "1")]);
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(t.contains("cannot be removed"), "{t}");
    assert_eq!(e.logs().len(), before, "{:?}", e.logs());
    assert!(e.link().is_dir());
    std::fs::remove_dir(e.link()).unwrap();
}
