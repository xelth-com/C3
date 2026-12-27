//! End-to-end tests of the `vibe` engine (`crates/c3/src/engines/vibe.rs`) against
//! `tests/fixtures/fake-vibe.{cmd,ps1}`. Never launches the real `vibe` CLI.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

const FAKE_CMD: &str = include_str!("fixtures/fake-vibe.cmd");
const FAKE_PS1: &str = include_str!("fixtures/fake-vibe.ps1");
const ADVISE: &str = r#"{"schema_version":"1","verdict":"ADVISE","verdict_reason":"checked vibe","reply_markdown":"reviewed","findings":[],"prior_findings":[],"unproven":[],"first_run_checklist":[]}"#;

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

fn safe_path() -> String {
    let path = std::env::var("PATH").unwrap_or_default();
    path.split(';')
        .filter(|d| {
            !d.is_empty()
                && !["vibe", "vibe.exe", "vibe.cmd"]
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
    let work = std::env::temp_dir().join(format!("c3-vibe-{tag}-{}-{nanos}", std::process::id()));
    let repo = work.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "t@e.com"]);
    git(&repo, &["config", "user.name", "T"]);
    std::fs::write(repo.join("app.txt"), "one\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    std::fs::create_dir_all(repo.join(".collab").join("t").join("handoffs")).unwrap();
    let home = work.join("codexhome");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), "model = \"gpt-5.1\"\n").unwrap();
    let uh = work.join("userhome");
    std::fs::create_dir_all(uh.join(".vibe")).unwrap();
    std::fs::write(
        uh.join(".vibe").join("auth_mechanism.json"),
        "{\"version\":1,\"mechanism\":\"api_key\",\"source\":\"explicit\"}\n",
    )
    .unwrap();
    let fake = work.join("fake-vibe.cmd");
    std::fs::write(&fake, FAKE_CMD.replace("\r\n", "\n").replace('\n', "\r\n")).unwrap();
    std::fs::write(work.join("fake-vibe.ps1"), FAKE_PS1).unwrap();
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
    fn cmd(&self, args: &[&str], env: &[(&str, &str)]) -> Command {
        let mut cmd = Command::new(c3_bin());
        for (k, _) in std::env::vars() {
            if k.starts_with("CODEX_CONSULT_")
                || k.starts_with("FAKE_")
                || k.starts_with("C3_")
                || k == "VIBE_HOME"
                || k == "MISTRAL_API_KEY"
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
            .env("CODEX_CONSULT_VIBE_EXE", &self.fake)
            .env("CODEX_CONSULT_TEST_MODE", "1")
            .env("CODEX_CONSULT_ROSTER", "none")
            .env("CODEX_CONSULT_HEALTH", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_PRIORS", "off")
            // (0.2.16) the vibe child's environment is an allow list: the fake's knobs reach it
            // only through the test pass prefix (test mode only)
            .env("CODEX_CONSULT_TEST_CHILD_ENV_PASS", "FAKE_VIBE_")
            .env("FAKE_VIBE_ARGV_LOG", &self.log)
            .env("FAKE_VIBE_REPLY", &self.reply);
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

    fn argv_logs(&self) -> Vec<Value> {
        let raw = std::fs::read_to_string(&self.log).unwrap_or_default();
        raw.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn turn_logs(&self) -> Vec<Value> {
        self.argv_logs()
            .into_iter()
            .filter(|l| l["kind"] == "turn")
            .collect()
    }

    /// The latest consultation's ledger entry.
    fn last_consult(&self) -> Value {
        let sessions: Value = serde_json::from_str(
            &std::fs::read_to_string(self.repo.join(".collab/t/sessions.json")).unwrap(),
        )
        .unwrap();
        sessions["codex"]["consults"]
            .as_array()
            .and_then(|a| a.last().cloned())
            .expect("a consultation entry")
    }

    /// A consultation of the vibe engine with `purpose`, plus `extra` arguments.
    fn consult(&self, purpose: &str, extra: &[&str], env: &[(&str, &str)]) -> Output {
        let brief = self.brief();
        let mut args: Vec<&str> = vec![
            "consult",
            "--task",
            "t",
            "--engine",
            "vibe",
            "--provider",
            "mistral",
            "--model",
            "mistral-large-4",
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

    /// The handoff files of the task other than the event streams (the reply and its record).
    fn handoff_texts(&self) -> String {
        let mut out = String::new();
        for ent in std::fs::read_dir(self.repo.join(".collab/t/handoffs"))
            .unwrap()
            .flatten()
        {
            let p = ent.path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if name.ends_with(".events.jsonl") || !p.is_file() {
                continue;
            }
            out.push_str(&std::fs::read_to_string(&p).unwrap_or_default());
        }
        out
    }
}

fn outcome(c: &Value) -> String {
    c["bridge_outcome"].as_str().unwrap_or("").to_string()
}

fn text(o: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn vibe_providers_and_dry_run_work_offline() {
    let e = setup("dry");
    let brief = e.brief();
    let prov = e.run(&["providers"], &[]);
    let pt = text(&prov);
    assert!(prov.status.success(), "{pt}");

    let dry = e.run(
        &[
            "consult",
            "--task",
            "t",
            "--engine",
            "vibe",
            "--provider",
            "mistral",
            "--model",
            "mistral-large-4",
            "--purpose",
            "framing",
            "--brief",
            &brief,
            "--prompt",
            "frame this",
            "--dry-run",
        ],
        &[],
    );
    let dt = text(&dry);
    assert!(dry.status.success(), "{dt}");
    assert!(dt.contains("--output streaming"), "{dt}");
    assert!(dt.contains("--model mistral-large-4"), "{dt}");
    assert!(dt.contains("--thinking high"), "{dt}");
    // (0.2.16) an allow list, the ask policy, no trust - on the command line itself
    let command = dt
        .lines()
        .find(|l| l.starts_with("command "))
        .unwrap_or_else(|| panic!("no command line: {dt}"));
    assert!(
        command.contains("--approval-policy ask --enabled-tools read_file"),
        "{command}"
    );
    for banned in ["--trust", "--auto-approve", "--disabled-tools"] {
        assert!(!command.contains(banned), "{banned}: {command}");
    }
}

/// (0.2.16, W2a-1/W1-1/W2a-9) What the vibe child receives: the read-only argv, an
/// allow-listed environment (its own key, no other vendor's credential, the operator's Vibe
/// override of a forced setting lost), MCP and the rest switched off - and the turn's temp prompt
/// file is gone once the run is over.
#[test]
fn vibe_child_gets_read_only_argv_and_allow_listed_env() {
    let e = setup("childenv");
    let o = e.consult(
        "diff-review",
        &[],
        &[
            ("FAKE_VIBE_TOOLCALL", "1"),
            ("MISTRAL_API_KEY", "test-not-a-key"),
            ("ZAI_API_KEY", "test-not-a-key"),
            ("ALIBABA_API_KEY", "test-not-a-key"),
            ("OPENAI_API_KEY", "test-not-a-key"),
            ("GIT_ASKPASS", "C:\\nowhere\\askpass.exe"),
            ("VIBE_ENABLE_MCP", "true"),
            ("VIBE_HOME", "C:\\nowhere\\vibe-home"),
            ("VIBE_SOMETHING", "C:\\nowhere\\vibe-config"),
            ("VIBE_TOKEN_STORE", "file"),
        ],
    );
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    assert!(outcome(&e.last_consult()).starts_with("usable"), "{t}");

    let turns = e.turn_logs();
    assert_eq!(turns.len(), 1, "{turns:?}");
    let l = &turns[0];
    let argv: Vec<&str> = l["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    for banned in [
        "--trust",
        "--auto-approve",
        "--disabled-tools",
        "--yolo",
        "--agent",
    ] {
        assert!(!argv.contains(&banned), "{banned} in {argv:?}");
    }
    let joined = argv.join(" ");
    assert!(
        joined.contains("--approval-policy ask --enabled-tools read_file"),
        "{joined}"
    );

    let env: Vec<&str> = l["env"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    let has = |n: &str| env.iter().any(|x| x.eq_ignore_ascii_case(n));
    for keep in [
        "PATH",
        "SystemRoot",
        "USERPROFILE",
        "MISTRAL_API_KEY",
        "VIBE_HOME",
    ] {
        assert!(has(keep), "{keep} missing from {env:?}");
    }
    for drop in [
        // (0.2.16, F02-3) no inherited VIBE_* setting but VIBE_HOME
        "VIBE_SOMETHING",
        "VIBE_TOKEN_STORE",
        "ZAI_API_KEY",
        "ALIBABA_API_KEY",
        "OPENAI_API_KEY",
        "GIT_ASKPASS",
        "CODEX_HOME",
        "CODEX_CONSULT_TEST_MODE",
        "CODEX_CONSULT_VIBE_EXE",
    ] {
        assert!(!has(drop), "{drop} leaked into {env:?}");
    }
    let s = &l["settings"];
    assert_eq!(s["VIBE_ENABLE_MCP"], "false", "{s}");
    assert_eq!(s["VIBE_ENABLE_CONNECTORS"], "false", "{s}");
    assert_eq!(s["VIBE_ENABLE_SUBAGENTS"], "false", "{s}");
    assert_eq!(s["VIBE_ENABLE_BACKGROUND_PROCESSES"], "false", "{s}");
    assert_eq!(s["VIBE_OUTSIDE_WORKDIR"], "deny", "{s}");
    assert_eq!(s["VIBE_BYPASS_TOOL_PERMISSIONS"], "false", "{s}");
    assert_eq!(s["VIBE_ENABLED_TOOLS"], r#"["read_file"]"#, "{s}");
    assert_eq!(s["C3_CHILD"], "1", "{s}");

    // (W2a-9) the prompt file existed for the turn and is removed afterwards
    assert_eq!(l["prompt_exists"], true, "{l}");
    let pf = l["prompt_file"].as_str().unwrap();
    assert!(pf.contains("codex-consult-prompt-"), "{pf}");
    assert!(
        !Path::new(pf).exists(),
        "the prompt file {pf} outlived the run"
    );
}

/// (W2a-11) The failure paths fail closed: a CLI error, a non-zero exit, a malformed session id
/// and a resume that comes back in another session are never a usable reply, and leave no prompt
/// file behind.
#[test]
fn vibe_failure_paths_are_never_usable() {
    let e = setup("fail");
    // (knob, value, what the outcome names)
    let cases = [
        ("FAKE_VIBE_ERROR", "invalid model id", "invalid model id"),
        ("FAKE_VIBE_EXIT", "3", "vibe exit 3"),
        ("FAKE_VIBE_SESSION", "bad", "not a valid vibe UUID"),
    ];
    for (name, value, want) in cases {
        let o = e.consult("framing", &[], &[(name, value)]);
        let t = text(&o);
        let c = e.last_consult();
        let oc = outcome(&c);
        assert!(!oc.starts_with("usable"), "{name}: {oc}\n{t}");
        assert!(oc.contains(want), "{name}: {oc}\n{t}");
    }

    // a resume that comes back in another session is refused, its session kept as a candidate only
    let o = e.consult("framing", &[], &[]);
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(
        e.last_consult()["thread"],
        "a3f84518-286a-6622-fa12-fbb16cafc223"
    );
    let o = e.consult(
        "framing",
        &[
            "--mode",
            "resume",
            "--thread",
            "a3f84518-286a-6622-fa12-fbb16cafc223",
        ],
        &[("FAKE_VIBE_SESSION", "other")],
    );
    let t = text(&o);
    let oc = outcome(&e.last_consult());
    assert!(!oc.starts_with("usable"), "{oc}\n{t}");
    assert!(oc.contains("not found"), "{oc}\n{t}");

    for l in e.turn_logs() {
        let pf = l["prompt_file"].as_str().unwrap_or("");
        assert!(!pf.is_empty() && !Path::new(pf).exists(), "{pf} survived");
    }
}

/// (W2a-3/W2a-4/W2a-5) The answer is the committed message; a late status update of a tool call
/// does not clear it; and a denied call is not a read - an acceptance whose only call was refused
/// is caught by the zero-tool guard and re-asked, never accepted.
#[test]
fn vibe_parser_takes_committed_answer_and_counts_real_reads() {
    let e = setup("parse");
    // a discarded draft before the answer and a late update of the read after it
    let o = e.consult(
        "diff-review",
        &[],
        &[
            ("FAKE_VIBE_TOOLCALL", "1"),
            ("FAKE_VIBE_DISCARDED", "1"),
            ("FAKE_VIBE_LATE", "1"),
        ],
    );
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    let c = e.last_consult();
    assert!(outcome(&c).starts_with("usable"), "{c}\n{t}");
    assert!(
        !e.handoff_texts().contains("DISCARDED DRAFT"),
        "the discarded draft reached the reply"
    );

    // the only call was a denied write: zero reads, the guard fires, the re-asks read nothing
    let o = e.consult("acceptance", &[], &[("FAKE_VIBE_DENIED", "1")]);
    let t = text(&o);
    let c = e.last_consult();
    let oc = outcome(&c);
    assert!(!oc.starts_with("usable"), "{oc}\n{t}");
    assert!(oc.contains("0 tool calls"), "{oc}\n{t}");
    assert_eq!(c["read_insist"]["final_tool_calls"], 0, "{c}");
}

#[test]
fn vibe_run_captures_usage_session_and_resume() {
    let e = setup("run");
    let brief = e.brief();
    let o = e.run(
        &[
            "consult",
            "--task",
            "t",
            "--engine",
            "vibe",
            "--provider",
            "mistral",
            "--model",
            "mistral-large-4",
            "--purpose",
            "diff-review",
            "--brief",
            &brief,
            "--prompt",
            "review it",
        ],
        &[("FAKE_VIBE_TOOLCALL", "1")],
    );
    let t = text(&o);
    assert!(o.status.success(), "{t}");

    let sessions: Value = serde_json::from_str(
        &std::fs::read_to_string(e.repo.join(".collab/t/sessions.json")).unwrap(),
    )
    .unwrap();
    let c0 = &sessions["codex"]["consults"][0];
    assert!(
        c0["bridge_outcome"]
            .as_str()
            .unwrap_or("")
            .starts_with("usable"),
        "outcome: {c0}"
    );
    assert_eq!(c0["reviewer"]["engine"], "vibe");
    assert_eq!(c0["thread"], "a3f84518-286a-6622-fa12-fbb16cafc223");
    assert_eq!(c0["usage"]["input_tokens"], 1200);
    assert_eq!(c0["usage"]["output_tokens"], 85);
    assert_eq!(c0["usage"]["cached_input_tokens"], 400);
    // (0.2.16, W2a-10) the credential route: Vibe's own record says `api_key`
    assert_eq!(
        c0["reviewer"]["provider_config"]["credential_mechanism"], "apikey",
        "{c0}"
    );

    let logs = e.argv_logs();
    let turn_log = logs.iter().find(|l| l["kind"] == "turn").unwrap();
    assert_eq!(turn_log["git_file"], true);
    assert_eq!(turn_log["model"], "mistral-large-4");

    // Resume omits --model and --thinking and passes --resume
    let o2 = e.run(
        &[
            "consult",
            "--task",
            "t",
            "--mode",
            "resume",
            "--thread",
            "a3f84518-286a-6622-fa12-fbb16cafc223",
            "--engine",
            "vibe",
            "--provider",
            "mistral",
            "--model",
            "mistral-large-4",
            "--purpose",
            "diff-review",
            "--brief",
            &brief,
            "--prompt",
            "continue",
        ],
        &[("FAKE_VIBE_RESUME_TOOLCALL", "1")],
    );
    assert!(o2.status.success(), "{}", text(&o2));
    let logs2 = e.argv_logs();
    let rlog = logs2.last().unwrap();
    assert_eq!(rlog["resume"], "a3f84518-286a-6622-fa12-fbb16cafc223");
    assert_eq!(rlog["model"], "");
    assert_eq!(rlog["thinking"], "");
}

#[test]
fn vibe_read_insist_and_rogue_write_guard() {
    let e = setup("guards");
    let brief = e.brief();
    let o = e.run(
        &[
            "consult",
            "--task",
            "t",
            "--engine",
            "vibe",
            "--provider",
            "mistral",
            "--model",
            "mistral-large-4",
            "--purpose",
            "acceptance",
            "--brief",
            &brief,
            "--prompt",
            "accept it",
        ],
        &[("FAKE_VIBE_RESUME_TOOLCALL", "2")],
    );
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    let sessions: Value = serde_json::from_str(
        &std::fs::read_to_string(e.repo.join(".collab/t/sessions.json")).unwrap(),
    )
    .unwrap();
    let c0 = &sessions["codex"]["consults"][0];
    assert!(
        c0["bridge_outcome"]
            .as_str()
            .unwrap_or("")
            .starts_with("usable"),
        "outcome: {c0}"
    );
    assert_eq!(c0["read_insist"]["final_tool_calls"], 2);

    // Rogue write inside the throwaway worktree fails the tree check
    let o_write = e.run(
        &[
            "consult",
            "--task",
            "t",
            "--engine",
            "vibe",
            "--provider",
            "mistral",
            "--model",
            "mistral-large-4",
            "--purpose",
            "framing",
            "--brief",
            &brief,
            "--prompt",
            "write test",
        ],
        &[("FAKE_VIBE_WRITE", "rogue.txt")],
    );
    assert!(!o_write.status.success(), "{}", text(&o_write));
}
