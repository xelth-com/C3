//! End-to-end tests of the `zcode` engine (`crates/c3/src/engines/zcode.rs`) against
//! `tests/fixtures/fake-zcode.{cmd,ps1}`. Never launches the real `zcode` CLI.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

const FAKE_CMD: &str = include_str!("fixtures/fake-zcode.cmd");
const FAKE_PS1: &str = include_str!("fixtures/fake-zcode.ps1");
const ADVISE: &str = r#"{"schema_version":"1","verdict":"ADVISE","verdict_reason":"checked zcode","reply_markdown":"reviewed","findings":[],"prior_findings":[],"unproven":[],"first_run_checklist":[]}"#;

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
                && !["zcode", "zcode.exe", "zcode.cmd"]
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
    let work = std::env::temp_dir().join(format!("c3-zcode-{tag}-{}-{nanos}", std::process::id()));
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
    std::fs::create_dir_all(uh.join(".zcode").join("v2")).unwrap();
    let fake = work.join("fake-zcode.cmd");
    std::fs::write(&fake, FAKE_CMD.replace("\r\n", "\n").replace('\n', "\r\n")).unwrap();
    std::fs::write(work.join("fake-zcode.ps1"), FAKE_PS1).unwrap();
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
                || k.starts_with("ZCODE_")
                || k == "ZAI_API_KEY"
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
            .env("ZAI_API_KEY", "dummy-zai-test-token")
            .env("CODEX_CONSULT_ZCODE_EXE", &self.fake)
            .env("CODEX_CONSULT_TEST_MODE", "1")
            .env("CODEX_CONSULT_ROSTER", "none")
            .env("CODEX_CONSULT_HEALTH", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_PRIORS", "off")
            .env("FAKE_ZCODE_ARGV_LOG", &self.log)
            .env("FAKE_ZCODE_REPLY", &self.reply);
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
fn zcode_providers_and_dry_run_work_offline() {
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
            "zcode",
            "--provider",
            "zcode",
            "--model",
            "GLM-5.4",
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
    assert!(dt.contains("--mode plan"), "{dt}");
    assert!(
        dt.contains("--disallowed-tools Write,Edit,Bash,TodoWrite,Skill"),
        "{dt}"
    );
    assert!(dt.contains("--output-format stream-json"), "{dt}");
}

#[test]
fn zcode_run_scrubs_markers_injects_config_cleans_up_and_resumes() {
    let e = setup("run");
    let brief = e.brief();
    // (0.2.16) leftovers a killed run left - in the old place (the temp folder) and in the private
    // folder - go once they are a day old; a fresh one and another tool's file stay
    let tmp = e.work.join("tmp");
    let private_dir = e.home.join("c3").join("zcode-prov");
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::create_dir_all(&private_dir).unwrap();
    let two_days_ago =
        std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 24 * 60 * 60);
    let put = |p: PathBuf, old: bool| -> PathBuf {
        std::fs::write(&p, "{}").unwrap();
        if old {
            std::fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(two_days_ago)
                .unwrap();
        }
        p
    };
    let stale_tmp = put(tmp.join("c3-zcode-prov-0ld0.json"), true);
    let stale_private = put(private_dir.join("c3-zcode-prov-0ld1.json"), true);
    let fresh_tmp = put(tmp.join("c3-zcode-prov-n3w0.json"), false);
    let foreign_tmp = put(tmp.join("someone-else.json"), true);
    let tmp_s = tmp.to_string_lossy().to_string();
    // Inject a parent host ZCODE_SESSION_ID to prove host-marker scrubbing still runs while
    // ZCODE_PERSONAL_PROVIDER_CONFIG_FILE injected via extra_env survives into the child.
    let o = e.run(
        &[
            "consult",
            "--task",
            "t",
            "--engine",
            "zcode",
            "--provider",
            "zcode",
            "--model",
            "GLM-5.4",
            "--purpose",
            "diff-review",
            "--brief",
            &brief,
            "--prompt",
            "review it",
        ],
        &[
            ("FAKE_ZCODE_TOOLCALL", "1"),
            ("ZCODE_SESSION_ID", "parent-session-should-scrub"),
            ("TMP", &tmp_s),
            ("TEMP", &tmp_s),
        ],
    );
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    assert!(
        !stale_tmp.exists() && !stale_private.exists(),
        "day-old provider files must be swept"
    );
    assert!(
        fresh_tmp.exists() && foreign_tmp.exists(),
        "a fresh provider file and another tool's file stay"
    );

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
    assert_eq!(c0["reviewer"]["engine"], "zcode");
    assert_eq!(c0["thread"], "sess_59079dbd-65b3-40f9-954b-a81341f842d4");
    assert_eq!(c0["usage"]["input_tokens"], 1800);
    assert_eq!(c0["usage"]["output_tokens"], 54);
    assert_eq!(c0["usage"]["cached_input_tokens"], 900);
    assert_eq!(c0["usage"]["reasoning_output_tokens"], 9);

    let logs = e.argv_logs();
    let turn_log = logs.iter().find(|l| l["kind"] == "turn").unwrap();
    assert_eq!(turn_log["git_file"], true);
    assert_eq!(turn_log["prompt_exists"], true);
    assert_eq!(turn_log["mode"], "plan");
    let env_list = turn_log["env"].as_array().unwrap();
    assert!(
        !env_list
            .iter()
            .any(|v| v.as_str() == Some("ZCODE_SESSION_ID")),
        "ZCODE_SESSION_ID must be scrubbed from child env"
    );
    assert!(
        env_list
            .iter()
            .any(|v| v.as_str() == Some("ZCODE_PERSONAL_PROVIDER_CONFIG_FILE")),
        "ZCODE_PERSONAL_PROVIDER_CONFIG_FILE must survive scrub via extra_env"
    );
    let cfg_json: Value =
        serde_json::from_str(turn_log["personal_cfg_text"].as_str().unwrap_or("")).unwrap();
    assert_eq!(
        cfg_json["config"]["defaultModelSelection"]["modelId"],
        "GLM-5.4"
    );
    assert_eq!(
        cfg_json["config"]["defaultModelSelection"]["options"]["reasoningLevel"],
        "high"
    );
    let cfg_path = turn_log["personal_cfg_path"].as_str().unwrap_or("");
    assert!(
        !cfg_path.is_empty() && !Path::new(cfg_path).exists(),
        "temp zcode provider config must be deleted after turn: {cfg_path}"
    );
    // (0.2.16) the file that carries ZAI_API_KEY lives in C3's private per-user folder, never in
    // the shared temp folder, and while the turn ran only this account could open it or its folder
    let private_dir = e.home.join("c3").join("zcode-prov");
    assert_eq!(
        Path::new(cfg_path).parent(),
        Some(private_dir.as_path()),
        "{cfg_path}"
    );
    assert_ne!(
        Path::new(cfg_path).parent(),
        Some(std::env::temp_dir().as_path()),
        "{cfg_path}"
    );
    for key in ["personal_cfg_acl", "personal_dir_acl"] {
        let acl = &turn_log[key];
        assert_eq!(acl["protected"], true, "{key}: {acl}");
        assert_eq!(acl["inherited"], 0, "{key}: {acl}");
        assert_eq!(acl["others"], 0, "{key}: {acl}");
        assert_eq!(acl["rules"], 1, "{key}: {acl}");
        assert_eq!(acl["owner_is_me"], true, "{key}: {acl}");
    }

    let o2 = e.run(
        &[
            "consult",
            "--task",
            "t",
            "--mode",
            "resume",
            "--thread",
            "sess_59079dbd-65b3-40f9-954b-a81341f842d4",
            "--engine",
            "zcode",
            "--provider",
            "zcode",
            "--model",
            "GLM-5.4",
            "--purpose",
            "diff-review",
            "--brief",
            &brief,
            "--prompt",
            "continue",
        ],
        &[("FAKE_ZCODE_RESUME_TOOLCALL", "1")],
    );
    assert!(o2.status.success(), "{}", text(&o2));
    let logs2 = e.argv_logs();
    let rlog = logs2.last().unwrap();
    assert_eq!(rlog["resume"], "sess_59079dbd-65b3-40f9-954b-a81341f842d4");
}

#[test]
fn zcode_read_insist_and_rogue_write_guard() {
    let e = setup("guards");
    let brief = e.brief();
    let o = e.run(
        &[
            "consult",
            "--task",
            "t",
            "--engine",
            "zcode",
            "--provider",
            "zcode",
            "--model",
            "GLM-5.4",
            "--purpose",
            "acceptance",
            "--brief",
            &brief,
            "--prompt",
            "accept it",
        ],
        &[("FAKE_ZCODE_RESUME_TOOLCALL", "2")],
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
            "zcode",
            "--provider",
            "zcode",
            "--model",
            "GLM-5.4",
            "--purpose",
            "framing",
            "--brief",
            &brief,
            "--prompt",
            "write test",
        ],
        &[("FAKE_ZCODE_WRITE", "rogue.txt")],
    );
    assert!(!o_write.status.success(), "{}", text(&o_write));
}
