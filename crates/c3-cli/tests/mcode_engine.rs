//! End-to-end tests of the `mcode` engine (`crates/c3/src/engines/mcode.rs`) against
//! `tests/fixtures/fake-mcode.{cmd,ps1}`. Never launches the real `mcode` CLI.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

const FAKE_CMD: &str = include_str!("fixtures/fake-mcode.cmd");
const FAKE_PS1: &str = include_str!("fixtures/fake-mcode.ps1");
const ADVISE: &str = r#"{"schema_version":"1","verdict":"ADVISE","verdict_reason":"checked mcode","reply_markdown":"reviewed","findings":[],"prior_findings":[],"unproven":[],"first_run_checklist":[]}"#;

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
                && !["mcode", "mcode.exe", "mcode.cmd"]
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
    let work = std::env::temp_dir().join(format!("c3-mcode-{tag}-{}-{nanos}", std::process::id()));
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
    std::fs::create_dir_all(uh.join(".minimax")).unwrap();
    let fake = work.join("fake-mcode.cmd");
    std::fs::write(&fake, FAKE_CMD.replace("\r\n", "\n").replace('\n', "\r\n")).unwrap();
    std::fs::write(work.join("fake-mcode.ps1"), FAKE_PS1).unwrap();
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
                || k == "MINIMAX_DATA_DIR"
                || k == "MINIMAX_API_KEY"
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
            .env("MINIMAX_API_KEY", "dummy-minimax-test-token")
            .env("CODEX_CONSULT_MCODE_EXE", &self.fake)
            .env("CODEX_CONSULT_TEST_MODE", "1")
            .env("CODEX_CONSULT_ROSTER", "none")
            .env("CODEX_CONSULT_HEALTH", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_PRIORS", "off")
            .env("FAKE_MCODE_ARGV_LOG", &self.log)
            .env("FAKE_MCODE_REPLY", &self.reply);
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
}

fn text(o: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn mcode_providers_and_dry_run_work_offline() {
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
            "mcode",
            "--provider",
            "minimax",
            "--model",
            "MiniMax-M4",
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
    assert!(dt.contains("exec --model minimax/MiniMax-M4"), "{dt}");
    assert!(dt.contains("--effort high"), "{dt}");
    assert!(dt.contains("--output-format stream-json"), "{dt}");
}

#[test]
fn mcode_run_captures_usage_session_config_cleanup_and_resume() {
    let e = setup("run");
    let brief = e.brief();
    let o = e.run(
        &[
            "consult",
            "--task",
            "t",
            "--engine",
            "mcode",
            "--provider",
            "minimax",
            "--model",
            "MiniMax-M4",
            "--purpose",
            "diff-review",
            "--brief",
            &brief,
            "--prompt",
            "review it",
        ],
        &[("FAKE_MCODE_TOOLCALL", "1")],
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
    assert_eq!(c0["reviewer"]["engine"], "mcode");
    assert_eq!(c0["thread"], "mvs_a2368115557c42b1a38d18fe3d06acdf");
    assert_eq!(c0["usage"]["input_tokens"], 1400);
    assert_eq!(c0["usage"]["output_tokens"], 72);
    assert_eq!(c0["usage"]["cached_input_tokens"], 600);

    let logs = e.argv_logs();
    let turn_log = logs.iter().find(|l| l["kind"] == "turn").unwrap();
    assert_eq!(turn_log["git_file"], true);
    assert_eq!(turn_log["model"], "minimax/MiniMax-M4");
    assert!(turn_log["stdin_len"].as_u64().unwrap_or(0) > 10);
    let cfg_text = turn_log["config_text"].as_str().unwrap_or("");
    assert!(cfg_text.contains("${MINIMAX_API_KEY}"), "{cfg_text}");
    assert!(!cfg_text.contains("dummy-minimax-test-token"), "{cfg_text}");
    assert!(cfg_text.contains("tools: [read, grep, glob]"), "{cfg_text}");
    let cfg_path = turn_log["config_path"].as_str().unwrap_or("");
    assert!(
        !cfg_path.is_empty() && !Path::new(cfg_path).exists(),
        "temp mcode config must be deleted after turn: {cfg_path}"
    );

    let o2 = e.run(
        &[
            "consult",
            "--task",
            "t",
            "--mode",
            "resume",
            "--thread",
            "mvs_a2368115557c42b1a38d18fe3d06acdf",
            "--engine",
            "mcode",
            "--provider",
            "minimax",
            "--model",
            "MiniMax-M4",
            "--purpose",
            "diff-review",
            "--brief",
            &brief,
            "--prompt",
            "continue",
        ],
        &[("FAKE_MCODE_RESUME_TOOLCALL", "1")],
    );
    assert!(o2.status.success(), "{}", text(&o2));
    let logs2 = e.argv_logs();
    let rlog = logs2.last().unwrap();
    assert_eq!(rlog["session"], "mvs_a2368115557c42b1a38d18fe3d06acdf");
}

#[test]
fn mcode_read_insist_and_rogue_write_guard() {
    let e = setup("guards");
    let brief = e.brief();
    let o = e.run(
        &[
            "consult",
            "--task",
            "t",
            "--engine",
            "mcode",
            "--provider",
            "minimax",
            "--model",
            "MiniMax-M4",
            "--purpose",
            "acceptance",
            "--brief",
            &brief,
            "--prompt",
            "accept it",
        ],
        &[("FAKE_MCODE_RESUME_TOOLCALL", "2")],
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

    let o_write = e.run(
        &[
            "consult",
            "--task",
            "t",
            "--engine",
            "mcode",
            "--provider",
            "minimax",
            "--model",
            "MiniMax-M4",
            "--purpose",
            "framing",
            "--brief",
            &brief,
            "--prompt",
            "write test",
        ],
        &[("FAKE_MCODE_WRITE", "rogue.txt")],
    );
    assert!(!o_write.status.success(), "{}", text(&o_write));
}
