//! (coordinator model) Integration tests for the Claude Code coordinator's model, read from the
//! session's own journal (`<CLAUDE_CONFIG_DIR>/projects/<folder>/<CLAUDE_CODE_SESSION_ID>.jsonl`, a
//! scratch folder here - never the real home), and for the senior-model rule every user of the
//! coordinator-lab rule applies alike: the panel draw, the bare default (the standing partner and
//! the routed draw), `c3 router explain` and `c3 providers`' "would select". Every check is a
//! `--dry-run` or a display command, so no model turn runs.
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
    let p = std::env::temp_dir().join(format!("c3-cc-hm-{tag}-{}-{nanos}", std::process::id()));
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

/// Opus first, so the standing partner's walk has to pass it over to reach Fable.
const ROSTER: &str = r#"{"roster_version":1,"reviewers":[{"provider":"anthropic","model":"claude-opus-5-5"},{"provider":"anthropic","model":"claude-fable-5-2"},{"provider":"gemini","model":"gemini-4-neon-high"}]}"#;

const SESSION: &str = "7b1c2d3e-4f50-4a6b-8c7d-9e0f1a2b3c4d";

struct Env {
    work: PathBuf,
    repo: PathBuf,
    home: PathBuf,
    fake: PathBuf,
    claude_config: PathBuf,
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

    let claude_config = work.join("claude-config");
    std::fs::create_dir_all(claude_config.join("projects").join("C--elsewhere")).unwrap();

    let roster = work.join("roster.json");
    std::fs::write(&roster, ROSTER).unwrap();

    Env {
        work,
        repo,
        home,
        fake,
        claude_config,
        roster,
    }
}

impl Env {
    /// The session's journal: a main-thread turn of `model`, then a sub-agent's Haiku turn (a
    /// sidechain, skipped) and a user line.
    fn write_journal(&self, model: &str) {
        let dir = self.claude_config.join("projects").join("C--work-repo");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("{SESSION}.jsonl")),
            format!(
                "{{\"type\":\"assistant\",\"isSidechain\":false,\"sessionId\":\"{SESSION}\",\"message\":{{\"model\":\"{model}\"}}}}\n{{\"type\":\"assistant\",\"isSidechain\":true,\"message\":{{\"model\":\"claude-haiku-5-5\"}}}}\n{{\"type\":\"user\",\"isSidechain\":false}}\n"
            ),
        )
        .unwrap();
    }

    /// `c3 <args>` as a Claude Code session would start it (`CLAUDECODE=1`, the session id, the
    /// scratch config dir); no inherited bridge, fake, C3, Claude or host variable.
    fn run(&self, args: &[&str], env: &[(&str, &str)], use_roster: bool) -> Output {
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
            .env("CLAUDECODE", "1")
            .env("CLAUDE_CODE_SESSION_ID", SESSION)
            .env("CLAUDE_CONFIG_DIR", &self.claude_config);
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd.args(args);
        cmd.output().expect("run c3")
    }

    fn consult(&self, extra: &[&str], env: &[(&str, &str)], use_roster: bool) -> Output {
        let mut args = vec!["consult", "--task", "t", "--prompt", "x"];
        args.extend_from_slice(extra);
        self.run(&args, env, use_roster)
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

fn reviewer_line(text: &str) -> &str {
    text.lines()
        .find(|l| l.starts_with("reviewer    :"))
        .unwrap_or("")
}

#[test]
fn claude_code_host_model_resolves_from_the_journal_and_respects_overrides() {
    let e = setup("dry-run");
    e.write_journal("claude-opus-5-5");

    // (a) the journal names the model of the latest main-thread turn: source host-model
    let out = e.consult(&["--dry-run"], &[], false);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let t = text(&out);
    let line = find_coordinator_line(&t);
    assert!(
        line.contains("anthropic :: claude-opus-5-5 [claude]")
            && line.contains("host claude-code")
            && line.contains("source host-model (the model of the latest Claude Code turn;"),
        "unexpected coordinator line: {line}\nfull:\n{t}"
    );
    assert!(!t.contains("claude-haiku-5-5"), "{t}");

    // (b) an explicit CODEX_CONSULT_COORDINATOR always wins
    let out = e.consult(
        &["--dry-run"],
        &[("CODEX_CONSULT_COORDINATOR", "openai :: gpt-5.1")],
        false,
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let t = text(&out);
    let line = find_coordinator_line(&t);
    assert!(
        line.contains("openai :: gpt-5.1") && line.contains("source explicit"),
        "unexpected explicit coordinator line: {line}\nfull:\n{t}"
    );

    // (c) C3_HOST_MODEL=off: the journal is not read
    let out = e.consult(&["--dry-run"], &[("C3_HOST_MODEL", "off")], false);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let t = text(&out);
    let line = find_coordinator_line(&t);
    assert!(
        line.contains("source inferred") && !line.contains("claude-opus-5-5"),
        "unexpected off coordinator line: {line}\nfull:\n{t}"
    );

    // (d) no journal of this session id: the host alone, as before
    let missing = setup("missing-journal");
    let out = missing.consult(&["--dry-run"], &[], false);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let t = text(&out);
    let line = find_coordinator_line(&t);
    assert!(
        line.contains("source inferred"),
        "unexpected missing-journal coordinator line: {line}\nfull:\n{t}"
    );
}

/// (coordinator model, B4) Every user of the rule decides alike under an Opus coordinator: on a
/// weighty purpose Fable (the senior family) may sit and Opus may not - the panel draw, the
/// standing partner of the bare default and `router explain`; on diff-review and on the
/// purpose-less "would select" of `c3 providers` the whole lab stays out.
#[test]
fn every_user_of_the_rule_lets_only_the_senior_model_through() {
    let e = setup("agree");
    e.write_journal("claude-opus-5-5");

    // the panel draw on acceptance
    let out = e.consult(
        &[
            "--panel",
            "--purpose",
            "acceptance",
            "--native-effort",
            "medium",
            "--dry-run",
        ],
        &[],
        true,
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let t = text(&out);
    let plan = t.split("\n=== panel ").next().unwrap_or_default();
    assert!(
        plan.contains(
            "1 reviewer(s) of the coordinator's lab (anthropic) not seated; name one with --require"
        ),
        "{plan}"
    );
    assert!(
        plan.contains("  #2 anthropic :: claude-fable-5-2 - member"),
        "{plan}"
    );
    assert!(
        plan.contains("  #3 gemini :: gemini-4-neon-high - member"),
        "{plan}"
    );
    assert!(
        !plan.contains("  #1 anthropic :: claude-opus-5-5 - member"),
        "{plan}"
    );

    // the panel draw on diff-review: the whole lab stays out
    let out = e.consult(
        &[
            "--panel",
            "--purpose",
            "diff-review",
            "--native-effort",
            "medium",
            "--dry-run",
        ],
        &[],
        true,
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let t = text(&out);
    let plan = t.split("\n=== panel ").next().unwrap_or_default();
    assert!(
        plan.contains(
            "2 reviewer(s) of the coordinator's lab (anthropic) not seated; name one with --require"
        ),
        "{plan}"
    );
    assert!(!plan.contains("claude-fable-5-2 - member"), "{plan}");

    // the bare default on acceptance (the standing partner's walk): Opus is passed over, Fable
    // takes the seat
    let out = e.consult(
        &[
            "--purpose",
            "acceptance",
            "--native-effort",
            "medium",
            "--dry-run",
        ],
        &[],
        true,
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let t = text(&out);
    assert!(
        reviewer_line(&t).starts_with("reviewer    : anthropic :: claude-fable-5-2"),
        "{t}"
    );
    assert!(
        t.contains(
            "1 reviewer(s) of the coordinator's lab (anthropic) not seated; name one with --provider"
        ),
        "{t}"
    );

    // the bare default on diff-review (the routed draw): only the other lab is left
    let out = e.consult(
        &[
            "--purpose",
            "diff-review",
            "--native-effort",
            "medium",
            "--dry-run",
        ],
        &[],
        true,
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let t = text(&out);
    assert!(
        reviewer_line(&t).starts_with("reviewer    : gemini :: gemini-4-neon-high"),
        "{t}"
    );

    // --provider still names Opus
    let out = e.consult(
        &[
            "--purpose",
            "acceptance",
            "--provider",
            "anthropic",
            "--model",
            "claude-opus-5-5",
            "--native-effort",
            "medium",
            "--dry-run",
        ],
        &[],
        true,
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let t = text(&out);
    assert!(
        reviewer_line(&t).starts_with("reviewer    : anthropic :: claude-opus-5-5"),
        "{t}"
    );

    // router explain on acceptance: Opus is marked out by the coordinator's lab, Fable is not
    let out = e.run(&["router", "explain", "--purpose", "acceptance"], &[], true);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let t = text(&out);
    let row = |lineage: &str| {
        t.lines()
            .find(|l| l.starts_with(lineage))
            .unwrap_or_else(|| panic!("no row {lineage}: {t}"))
            .to_string()
    };
    assert!(
        row("anthropic :: claude-opus-5-5 ").contains("coordinator's lab (anthropic)"),
        "{t}"
    );
    assert!(
        !row("anthropic :: claude-fable-5-2 ").contains("coordinator's lab"),
        "{t}"
    );

    // c3 providers: the purpose-less walk keeps the whole lab out
    let out = e.run(&["providers"], &[], true);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let t = text(&out);
    let line = t
        .lines()
        .find(|l| l.contains(" -> would select "))
        .unwrap_or_else(|| panic!("no would-select line: {t}"));
    assert!(
        line.contains(" -> would select gemini :: gemini-4-neon-high"),
        "{line}"
    );
}
