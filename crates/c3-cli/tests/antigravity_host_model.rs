//! Integration tests for Antigravity host-model resolution from `transcript.jsonl`.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn c3_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_c3"))
}

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!("c3-agy-hm-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn git(repo: &Path, args: &[&str]) {
    let st = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .status()
        .expect("git on PATH");
    assert!(st.success(), "git {args:?}");
}

fn scrub_vendor_credentials(cmd: &mut Command) {
    for (k, _) in std::env::vars_os() {
        let Some(name) = k.to_str() else { continue };
        let upper = name.to_ascii_uppercase();
        if c3::maintain::env::is_secret_env(name) || upper == "GROK_HOME" || upper == "AGY_ACCOUNT"
        {
            cmd.env_remove(&k);
        }
    }
}

const FAKE_CMD: &str = "@echo off\r\nset \"FAKE_CODEX_ARGS=%*\"\r\npowershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0fake-codex.ps1\"\r\nexit /b %ERRORLEVEL%\r\n";

const FAKE_PS1: &str = r#"$ErrorActionPreference = 'Stop'
$raw = [string]$env:FAKE_CODEX_ARGS
if ($raw -match '--version') { Write-Output 'codex-cli 0.155.1-fake'; exit 0 }
if ($raw -match '^\s*login\s+status(\s|$)') { [Console]::Error.WriteLine('Logged in using ChatGPT'); exit 0 }
exit 0
"#;

const CODEX_TOML: &str = r#"model = "gpt-5.1"

[model_providers.anthropic]
base_url = "https://example.invalid/v1"
env_key = "RT_ZAI_KEY"
wire_api = "responses"

[model_providers.gemini]
base_url = "https://example.invalid/v1"
env_key = "RT_ZAI_KEY"
wire_api = "responses"
"#;

const ROSTER_ANTHROPIC_AND_GEMINI: &str = r#"{"roster_version":1,"reviewers":[{"provider":"anthropic","model":"claude-opus-5-5-high"},{"provider":"gemini","model":"gemini-4-neon-high"}]}"#;

const CONV_ID: &str = "0f0e1d2c-3b4a-5968-7766-554433221100";

struct Env {
    work: PathBuf,
    repo: PathBuf,
    home: PathBuf,
    fake: PathBuf,
    app_data: PathBuf,
    roster: PathBuf,
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.work);
    }
}

fn setup(tag: &str) -> Env {
    let work = scratch(tag);
    let repo = work.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "t@e.com"]);
    git(&repo, &["config", "user.name", "T"]);
    std::fs::write(repo.join("app.txt"), "one\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);

    let home = work.join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), CODEX_TOML).unwrap();

    let fake = work.join("fake-codex.cmd");
    std::fs::write(&fake, FAKE_CMD).unwrap();
    std::fs::write(work.join("fake-codex.ps1"), FAKE_PS1).unwrap();
    std::fs::create_dir_all(work.join("userhome")).unwrap();

    let app_data = work.join("antigravity-appdata");
    std::fs::create_dir_all(&app_data).unwrap();

    let roster = work.join("roster.json");
    std::fs::write(&roster, ROSTER_ANTHROPIC_AND_GEMINI).unwrap();

    Env {
        work,
        repo,
        home,
        fake,
        app_data,
        roster,
    }
}

impl Env {
    fn write_transcript(&self, body: &str) {
        let dir = self
            .app_data
            .join("brain")
            .join(CONV_ID)
            .join(".system_generated")
            .join("logs");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("transcript.jsonl"), body).unwrap();
    }

    fn consult(&self, extra: &[&str], env: &[(&str, &str)], use_roster: bool) -> Output {
        let mut cmd = Command::new(c3_bin());
        for (k, _) in std::env::vars() {
            if k.starts_with("CODEX_CONSULT_")
                || k.starts_with("FAKE_")
                || k.starts_with("C3_")
                || k.starts_with("CLAUDE")
                || c3_core::host::is_host_marker(&k)
            {
                cmd.env_remove(&k);
            }
        }
        scrub_vendor_credentials(&mut cmd);
        cmd.current_dir(&self.repo)
            .env("CODEX_HOME", &self.home)
            .env("HOME", self.work.join("userhome"))
            .env("USERPROFILE", self.work.join("userhome"))
            .env("RT_ZAI_KEY", "zai-test-key")
            .env("CODEX_CONSULT_EXE", &self.fake)
            .env(
                "CODEX_CONSULT_ROSTER",
                if use_roster {
                    self.roster.as_os_str()
                } else {
                    std::ffi::OsStr::new("none")
                },
            )
            .env("CODEX_CONSULT_HEALTH", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_PRIORS", "off")
            .env("ANTIGRAVITY_AGENT", "1")
            .env("ANTIGRAVITY_APP_DATA_DIR", &self.app_data)
            .env("ANTIGRAVITY_CONVERSATION_ID", CONV_ID);
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd.args(["consult", "--task", "t", "--prompt", "x"]);
        cmd.args(extra);
        cmd.output().expect("run c3")
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
    .replace("\r\n", "\n")
}

fn find_coordinator_line(text: &str) -> &str {
    text.lines()
        .find(|l| l.trim_start().starts_with("coordinator :"))
        .unwrap_or("")
}

#[test]
fn antigravity_host_model_resolves_from_transcript_and_respects_overrides() {
    let e = setup("dry-run");
    e.write_transcript(concat!(
        "{\"step_index\":1,\"source\":\"MODEL\",\"model\":\"gemini-4-neon-medium\"}\n",
        "{\"step_index\":2,\"source\":\"MODEL\",\"model\":\"claude-opus-5-5-high\"}\n",
        "{\"step_index\":3,\"source\":\"MODEL\",\"model\":\"partial"
    ));

    // (a) Transcript present -> coordinator reads claude-opus-5-5-high as source host-model.
    let out = e.consult(&["--dry-run"], &[], false);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let out_text = text(&out);
    let coord_line = find_coordinator_line(&out_text);
    assert!(
        coord_line.contains("claude-opus-5-5-high")
            && coord_line.contains("host antigravity")
            && coord_line.contains("source host-model"),
        "unexpected coordinator line: {coord_line}\nfull:\n{out_text}"
    );

    // (b) Explicit CODEX_CONSULT_COORDINATOR always wins.
    let out_exp = e.consult(
        &["--dry-run"],
        &[("CODEX_CONSULT_COORDINATOR", "openai :: gpt-5.1")],
        false,
    );
    assert_eq!(out_exp.status.code(), Some(0), "{}", text(&out_exp));
    let exp_text = text(&out_exp);
    let exp_line = find_coordinator_line(&exp_text);
    assert!(
        exp_line.contains("openai :: gpt-5.1") && exp_line.contains("source explicit"),
        "unexpected explicit coordinator line: {exp_line}\nfull:\n{exp_text}"
    );

    // (c) C3_HOST_MODEL=off disables transcript lookup -> source inferred.
    let out_off = e.consult(&["--dry-run"], &[("C3_HOST_MODEL", "off")], false);
    assert_eq!(out_off.status.code(), Some(0), "{}", text(&out_off));
    let off_text = text(&out_off);
    let off_line = find_coordinator_line(&off_text);
    assert!(
        off_line.contains("source inferred") && !off_line.contains("claude-opus-5-5-high"),
        "unexpected off coordinator line: {off_line}\nfull:\n{off_text}"
    );

    // (d) No transcript file -> source inferred.
    let e_missing = setup("missing-transcript");
    let out_missing = e_missing.consult(&["--dry-run"], &[], false);
    assert_eq!(out_missing.status.code(), Some(0), "{}", text(&out_missing));
    let missing_text = text(&out_missing);
    let missing_line = find_coordinator_line(&missing_text);
    assert!(
        missing_line.contains("source inferred"),
        "unexpected missing-transcript coordinator line: {missing_line}\nfull:\n{missing_text}"
    );
}

#[test]
fn antigravity_host_model_panel_skips_claude_and_seats_gemini() {
    let e = setup("panel-lab");
    e.write_transcript(
        "{\"step_index\":1,\"source\":\"MODEL\",\"model\":\"claude-opus-5-5-high\"}\n",
    );

    let out = e.consult(
        &[
            "--panel",
            "--purpose",
            "framing",
            "--native-effort",
            "medium",
            "--dry-run",
        ],
        &[],
        true,
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let out_text = text(&out);
    let plan = out_text.split("\n=== panel ").next().unwrap_or_default();
    assert!(
        plan.contains("1 reviewer(s) of the coordinator's lab (anthropic) not seated; name one with --require"),
        "expected anthropic lab skip in plan:\n{plan}"
    );
    assert!(
        plan.contains("  #2 gemini :: gemini-4-neon-high - member, n=1, handoff 01"),
        "expected gemini reviewer seated in plan:\n{plan}"
    );
}
