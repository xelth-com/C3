//! (wave 5 of the compatibility track) The last known gaps before the 0.2.0 acceptance, end to
//! end through the real `c3` binary against a fake codex `.cmd` launcher - the Rust mirror of the
//! plugin's harness-host checks:
//!
//! - PREFIX D6 (the plugin's wave 27c): `--brief-prefix` / `CODEX_CONSULT_BRIEF_PREFIX`, a reply
//!   prefix and a non-slug refused before anything starts (the dry run too), the dry run's
//!   `brief prefix:` line; TESTLINE D12: a refused run says nothing of test mode;
//! - REFUSE D3: an unparseable `CODEX_CONSULT_COORDINATOR` refused with the plugin's character
//!   rule (`Get-IdentityStringProblem`), the dry run and a real run alike, nothing written.
//!
//! Nothing reaches a real provider or intake. Windows only (the fake codex is a `.cmd` wrapper
//! around a PowerShell script, as the plugin's `fake-codex.cmd`).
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
    let p = std::env::temp_dir().join(format!("c3-w5-{tag}-{}-{nanos}", std::process::id()));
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

const FAKE_CMD: &str = "@echo off\r\nset \"FAKE_CODEX_ARGS=%*\"\r\npowershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0fake-codex.ps1\"\r\nexit /b %ERRORLEVEL%\r\n";

/// `--version`, `login status`, and an exec turn that copies `FAKE_CODEX_REPLY` to the `-o` file.
const FAKE_PS1: &str = r#"$ErrorActionPreference = 'Stop'
$raw = [string]$env:FAKE_CODEX_ARGS
if ($raw -match '--version') { Write-Output 'codex-cli 0.155.1-fake'; exit 0 }
if ($raw -match '^\s*login\s+status(\s|$)') { [Console]::Error.WriteLine('Logged in using ChatGPT'); exit 0 }
$o = $null
if ($raw -match '(?:^| )-o (?:"([^"]+)"|(\S+))') { $o = $(if ($Matches[1]) { $Matches[1] } else { $Matches[2] }) }
$null = [Console]::In.ReadToEnd()
$tid = [guid]::NewGuid().ToString()
[Console]::Out.Write("{""type"":""thread.started"",""thread_id"":""$tid""}`n")
[Console]::Out.Write("{""type"":""turn.started""}`n")
if ($o -and $env:FAKE_CODEX_REPLY) { [IO.File]::Copy($env:FAKE_CODEX_REPLY, $o, $true) }
[Console]::Out.Write("{""type"":""turn.completed"",""usage"":{""input_tokens"":1000,""cached_input_tokens"":200,""output_tokens"":300}}`n")
exit 0
"#;

const ADVISE: &str = r#"{"schema_version":"1","verdict":"ADVISE","verdict_reason":"r","reply_markdown":"m","findings":[],"prior_findings":[],"unproven":[],"first_run_checklist":[]}"#;

const CODEX_TOML: &str = "model = \"gpt-5.1\"\n";

struct Env {
    work: PathBuf,
    repo: PathBuf,
    home: PathBuf,
    fake: PathBuf,
    reply: PathBuf,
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
    let reply = work.join("advise.json");
    std::fs::write(&reply, ADVISE).unwrap();
    std::fs::create_dir_all(work.join("userhome")).unwrap();
    Env {
        work,
        repo,
        home,
        fake,
        reply,
    }
}

impl Env {
    /// `c3 consult --task t --prompt x <extra>` in the repo with only this test's switches (no
    /// inherited bridge, fake or C3 variable), telemetry off, test mode on.
    fn consult(&self, extra: &[&str], env: &[(&str, &str)]) -> Output {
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
        cmd.current_dir(&self.repo)
            .env("CODEX_HOME", &self.home)
            .env("HOME", self.work.join("userhome"))
            .env("USERPROFILE", self.work.join("userhome"))
            .env("CODEX_CONSULT_EXE", &self.fake)
            .env("CODEX_CONSULT_ROSTER", "none")
            .env("CODEX_CONSULT_HEALTH", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("CODEX_CONSULT_TEST_MODE", "1")
            .env("C3_TELEMETRY_HUB", "http://127.0.0.1:9/T")
            .env("C3_PRIORS", "off")
            .env("FAKE_CODEX_REPLY", &self.reply);
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd.args(["consult", "--task", "t", "--prompt", "x"]);
        cmd.args(extra);
        cmd.output().expect("run c3")
    }

    fn collab(&self) -> PathBuf {
        self.repo.join(".collab")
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

fn first(o: &Output) -> String {
    text(o).lines().next().unwrap_or("").to_string()
}

// ------------------------------------------------------------------ PREFIX D6

/// harness-host PREFIX D6 #1: a reply prefix (every engine's) is refused as the brief prefix -
/// `--brief-prefix` and `CODEX_CONSULT_BRIEF_PREFIX` alike, the dry run too (exit 1, nothing
/// written, no test-mode line: TESTLINE D12); a prefix that is not a lowercase slug too.
#[test]
fn a_reply_prefix_or_a_non_slug_is_refused_as_the_brief_prefix() {
    let e = setup("prefix-refused");
    for p in [
        "codex",
        "agy",
        "muse",
        "claudecode",
        "grok",
        "kimi",
        "vibe",
        "mcode",
        "zcode",
        "mimo",
        "qwen",
        "http",
    ] {
        let o = e.consult(&["--dry-run", "--brief-prefix", p], &[]);
        assert_eq!(o.status.code(), Some(1), "{}", text(&o));
        assert!(
            first(&o).starts_with(&format!(
                "codex-consult: the brief prefix '{p}' (--brief-prefix) is a reply prefix: the bridge names its replies handoffs/<NN>-<codex|agy|muse|claudecode|grok|kimi|vibe|mcode|zcode|mimo|qwen|http>-<slug>.*; give the coordinator's briefs a prefix of their own (the default: claude); nothing was started."
            )),
            "{}",
            text(&o)
        );
        assert!(!text(&o).contains("test mode is ON"), "{}", text(&o));
    }
    let o = e.consult(&["--dry-run"], &[("CODEX_CONSULT_BRIEF_PREFIX", "agy")]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        first(&o).contains("'agy' (CODEX_CONSULT_BRIEF_PREFIX) is a reply prefix"),
        "{}",
        text(&o)
    );
    let o = e.consult(&["--dry-run", "--brief-prefix", "Bad_Prefix"], &[]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        first(&o),
        "codex-consult: the brief prefix 'Bad_Prefix' (--brief-prefix) must be a lowercase slug (a letter, then letters, digits or dashes; at most 32 characters); nothing was started."
    );
    // a real run is refused the same way, before anything is written
    let o = e.consult(&["--brief-prefix", "muse"], &[]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(!e.collab().exists(), "nothing written");
}

/// harness-host PREFIX D6 #2: the default stays `claude`; `CODEX_CONSULT_BRIEF_PREFIX=codexhost`
/// names another host's briefs; the flag wins over the variable; a real run with its own prefix
/// goes on (the bridge never writes a brief).
#[test]
fn the_dry_run_names_the_brief_prefix_and_its_source() {
    let e = setup("prefix-line");
    let o = e.consult(&["--dry-run"], &[]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(
        text(&o).lines().any(|l| l
            == "brief prefix: claude (the default) - the coordinator's briefs are handoffs/<NN>-claude-<slug>.md, this reply 01-codex-reply.*"),
        "{}",
        text(&o)
    );
    let o = e.consult(
        &["--dry-run"],
        &[("CODEX_CONSULT_BRIEF_PREFIX", "codexhost")],
    );
    assert!(
        text(&o).lines().any(|l| l.starts_with(
            "brief prefix: codexhost (CODEX_CONSULT_BRIEF_PREFIX) - the coordinator's briefs are handoffs/<NN>-codexhost-<slug>.md"
        )),
        "{}",
        text(&o)
    );
    let o = e.consult(
        &["--dry-run", "--brief-prefix", "lead", "--reply-name", "r2"],
        &[("CODEX_CONSULT_BRIEF_PREFIX", "codexhost")],
    );
    assert!(
        text(&o).lines().any(|l| l
            == "brief prefix: lead (-BriefPrefix) - the coordinator's briefs are handoffs/<NN>-lead-<slug>.md, this reply 01-codex-r2.*"),
        "{}",
        text(&o)
    );
    let o = e.consult(&["--brief-prefix", "lead"], &[]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
}

// ------------------------------------------------------------------ REFUSE D3

/// harness-host REFUSE D3: a `CODEX_CONSULT_COORDINATOR` that does not parse refuses the dry run
/// and a real run with the plugin's wording - the character rule of a provider label and a model
/// id (`::`, `[`, `]`, `|`, `,`, `#`) - and nothing is written; interior blanks are no refusal.
#[test]
fn an_unparseable_coordinator_is_refused_with_the_plugins_wording() {
    let e = setup("refuse");
    let o = e.consult(&["--dry-run"], &[("CODEX_CONSULT_COORDINATOR", "open::ai")]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert_eq!(
        first(&o),
        "codex-consult: CODEX_CONSULT_COORDINATOR='open::ai' cannot be used: the provider 'open::ai' must not contain '::' - give '<provider> :: <model>' (optionally ' [<engine>]'), a roster position '#<n>' or a provider label; nothing was started."
    );
    let o = e.consult(&[], &[("CODEX_CONSULT_COORDINATOR", "openai :: gpt|5")]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(
        first(&o).starts_with(
            "codex-consult: CODEX_CONSULT_COORDINATOR='openai :: gpt|5' cannot be used: the model 'gpt|5' must not contain '|'"
        ),
        "{}",
        text(&o)
    );
    assert!(!e.collab().exists(), "nothing written");
    let o = e.consult(
        &["--dry-run"],
        &[("CODEX_CONSULT_COORDINATOR", "open ai :: gpt 5")],
    );
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(
        text(&o).contains("coordinator : open ai :: gpt 5; host "),
        "{}",
        text(&o)
    );
}

// ------------------------------------------------------------------ WARN D3

/// harness-host WARN D3 (the rows C3 can meet - not the multi-host `host codex` ones): a real run
/// whose coordinator is given as a label (`openai`) in a Claude Code host is a WARNING, never a
/// refusal; the ledger's coordinator is the resolved triple {openai, gpt-5.1 (the config's model -
/// no roster), codex, claude-code, explicit}, `warnings[]` holds the self-review warning and the
/// console printed it; another coordinator model seats no warning.
#[test]
fn the_coordinators_own_model_seated_is_a_warning_with_the_resolved_triple() {
    let e = setup("warn");
    let o = e.consult(
        &["--reply-name", "w"],
        &[("CODEX_CONSULT_COORDINATOR", "openai"), ("CLAUDECODE", "1")],
    );
    let t = text(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    assert!(
        t.contains("WARNING: coordinator: openai :: gpt-5.1 is the coordinator"),
        "{t}"
    );
    let p = e.repo.join(".collab").join("t").join("sessions.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    let last = v["codex"]["consults"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    let c = &last["coordinator"];
    assert_eq!(
        (
            c["provider"].as_str(),
            c["model"].as_str(),
            c["engine"].as_str(),
            c["host"].as_str(),
            c["source"].as_str()
        ),
        (
            Some("openai"),
            Some("gpt-5.1"),
            Some("codex"),
            Some("claude-code"),
            Some("explicit")
        ),
        "{c}"
    );
    let own = last["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| {
            w.as_str()
                .unwrap_or("")
                .contains("a second opinion from the coordinator's own model")
        })
        .count();
    assert_eq!(own, 1, "{}", last["warnings"]);
    let o = e.consult(
        &["--dry-run"],
        &[("CODEX_CONSULT_COORDINATOR", "ZAI :: glm-5.3")],
    );
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(!text(&o).contains("WARNING: coordinator:"), "{}", text(&o));
}

/// fixes27c COORD D11/D12 with the plugin's `Format-CoordinatorText` / `Format-CoordinatorId`: a
/// coordinator no roster entry matches - the dry run's line ends "(not in the roster - no reviewer
/// can match it)", the real run says "coordinator: openai :: gpt-9 (not in the roster ...)"; a `#9`
/// with no seat is shown as "#9 (names no roster position here); host ..." and gets no D11 line;
/// a codex coordinator carries no ` [codex]`.
#[test]
fn the_coordinator_line_is_the_plugins() {
    let e = setup("coordline");
    let roster = e.work.join("roster.json");
    std::fs::write(
        &roster,
        r#"{"roster_version":1,"reviewers":[{"provider":"openai","model":"gpt-5.1"}]}"#,
    )
    .unwrap();
    let r = roster.to_string_lossy().to_string();
    let line = |o: &Output| {
        text(o)
            .lines()
            .find(|l| l.starts_with("coordinator : "))
            .unwrap_or("")
            .to_string()
    };
    let o = e.consult(
        &["--dry-run"],
        &[
            ("CODEX_CONSULT_ROSTER", r.as_str()),
            ("CODEX_CONSULT_COORDINATOR", "openai :: gpt-9"),
        ],
    );
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let l = line(&o);
    assert!(
        l.starts_with("coordinator : openai :: gpt-9; host ")
            && l.ends_with("; source explicit (not in the roster - no reviewer can match it)"),
        "{l}"
    );
    let o = e.consult(
        &["--reply-name", "c1"],
        &[
            ("CODEX_CONSULT_ROSTER", r.as_str()),
            ("CODEX_CONSULT_COORDINATOR", "openai :: gpt-9"),
        ],
    );
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(
        text(&o)
            .lines()
            .any(|l| l
                == "coordinator: openai :: gpt-9 (not in the roster - no reviewer can match it)"),
        "{}",
        text(&o)
    );
    let o = e.consult(
        &["--dry-run"],
        &[
            ("CODEX_CONSULT_ROSTER", r.as_str()),
            ("CODEX_CONSULT_COORDINATOR", "#9"),
        ],
    );
    let l = line(&o);
    assert!(
        l.starts_with("coordinator : #9 (names no roster position here); host ")
            && l.ends_with("; source explicit"),
        "{l}"
    );
    let o = e.consult(
        &["--dry-run"],
        &[
            ("CODEX_CONSULT_ROSTER", r.as_str()),
            ("CODEX_CONSULT_COORDINATOR", "#1"),
        ],
    );
    let l = line(&o);
    assert!(
        l.starts_with("coordinator : openai :: gpt-5.1; host "),
        "{l}"
    );
}

#[test]
fn codex_tool_call_identifies_the_host_and_ipc_is_recorded_by_name() {
    let e = setup("codexhost");
    let out = e.consult(
        &["--reply-name", "codex-host"],
        &[
            ("CODEX_TOOL_CALL_ID", "call-fixture"),
            ("CODEX_APP_TOOLS_PIPE_PATH", "pipe-fixture"),
            ("BROWSER_USE_ACCESS_EXECUTOR_ID", "executor-fixture"),
        ],
    );
    assert!(out.status.success(), "{}", text(&out));
    let json = std::fs::read_to_string(e.collab().join("t/sessions.json")).unwrap();
    let ledger: serde_json::Value = serde_json::from_str(&json).unwrap();
    let entry = ledger["codex"]["consults"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    assert_eq!(entry["coordinator"]["host"], "codex");
    assert_eq!(entry["coordinator"]["host_by"], "markers");
    assert_eq!(
        entry["child_env_scrubbed"],
        serde_json::json!([
            "BROWSER_USE_ACCESS_EXECUTOR_ID",
            "CODEX_APP_TOOLS_PIPE_PATH",
            "CODEX_TOOL_CALL_ID"
        ])
    );
    for seed in ["call-fixture", "pipe-fixture", "executor-fixture"] {
        assert!(!json.contains(seed));
    }
}

#[test]
fn antigravity_markers_record_host_and_scrub_names_without_agy_account() {
    let e = setup("agyhost");
    let o = e.consult(
        &["--reply-name", "agy"],
        &[
            ("ANTIGRAVITY_AGENT", "1"),
            ("ANTIGRAVITY_CSRF_TOKEN", "secret-csrf"),
            ("ANTIGRAVITY_LS_ADDRESS", "127.0.0.1:9999"),
            ("AGY_ACCOUNT", "work-acc"),
        ],
    );
    let t = text(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    let p = e.repo.join(".collab").join("t").join("sessions.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    let entry = v["codex"]["consults"].as_array().unwrap().last().unwrap();
    assert_eq!(entry["coordinator"]["host"], "antigravity");
    assert_eq!(entry["coordinator"]["host_by"], "markers");
    assert_eq!(entry["coordinator"]["source"], "inferred");
    let scrubbed: Vec<String> = entry["child_env_scrubbed"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect();
    assert!(
        scrubbed.contains(&"ANTIGRAVITY_AGENT".to_string()),
        "{scrubbed:?}"
    );
    assert!(
        scrubbed.contains(&"ANTIGRAVITY_CSRF_TOKEN".to_string()),
        "{scrubbed:?}"
    );
    assert!(
        scrubbed.contains(&"ANTIGRAVITY_LS_ADDRESS".to_string()),
        "{scrubbed:?}"
    );
    assert!(
        !scrubbed.contains(&"AGY_ACCOUNT".to_string()),
        "AGY_ACCOUNT must not be scrubbed: {scrubbed:?}"
    );
}

#[test]
fn muse_markers_record_host_and_scrub_names_without_release_info() {
    let e = setup("musehost");
    let o = e.consult(
        &["--reply-name", "muse1"],
        &[
            ("MUSE_SESSION_ID", "sess-1"),
            ("MUSE_THREAD_ID", "thread-1"),
            ("MUSE_TOOL_USE_ID", "tool-1"),
            ("MUSE_RELEASE_INFO", "release-info"),
        ],
    );
    let t = text(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    let p = e.repo.join(".collab").join("t").join("sessions.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    let entry = v["codex"]["consults"].as_array().unwrap().last().unwrap();
    assert_eq!(entry["coordinator"]["host"], "muse");
    assert_eq!(entry["coordinator"]["host_by"], "markers");
    assert_eq!(entry["coordinator"]["source"], "inferred");
    let scrubbed: Vec<String> = entry["child_env_scrubbed"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect();
    assert!(
        scrubbed.contains(&"MUSE_SESSION_ID".to_string()),
        "{scrubbed:?}"
    );
    assert!(
        scrubbed.contains(&"MUSE_THREAD_ID".to_string()),
        "{scrubbed:?}"
    );
    assert!(
        scrubbed.contains(&"MUSE_TOOL_USE_ID".to_string()),
        "{scrubbed:?}"
    );
    assert!(
        !scrubbed.contains(&"MUSE_RELEASE_INFO".to_string()),
        "MUSE_RELEASE_INFO must not be scrubbed: {scrubbed:?}"
    );
}

#[test]
fn muse_detach_uses_muse_notice_and_skips_compact_hint() {
    let e = setup("musedetach");
    let o = e.consult(&["--detach", "--reply-name", "d1"], &[("C3_HOST", "muse")]);
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(
        stderr.contains("waiting rule (Muse):"),
        "expected muse waiting notice on stderr: {stderr}"
    );
    assert!(
        !stderr.contains("compact now (wave boundary):"),
        "muse must not print R30 /compact hint: {stderr}"
    );
    assert!(
        !stderr.contains("ScheduleWakeup"),
        "muse must not print ScheduleWakeup notice: {stderr}"
    );
}

#[test]
fn antigravity_detach_uses_antigravity_notice_and_skips_compact_hint() {
    let e = setup("agydetach");
    let o = e.consult(
        &["--detach", "--reply-name", "d1"],
        &[("C3_HOST", "antigravity")],
    );
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(
        stderr.contains("waiting rule (Antigravity):"),
        "expected antigravity waiting notice on stderr: {stderr}"
    );
    assert!(
        !stderr.contains("compact now (wave boundary):"),
        "antigravity must not print R30 /compact hint: {stderr}"
    );
}

#[test]
fn kimi_markers_record_host_and_scrub_only_session_identity() {
    let e = setup("kimihost");
    let o = e.consult(
        &["--reply-name", "kimi-host"],
        &[
            ("KIMI_CODE_SESSION_ID", "session-marker"),
            ("KIMI_CODE_WORKSPACE_ID", "workspace-marker"),
            ("KIMI_API_KEY", "kept-provider-setting"),
            ("KIMI_CODE_HOME", "kept-home-setting"),
        ],
    );
    let t = text(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    let p = e.repo.join(".collab").join("t").join("sessions.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    let entry = v["codex"]["consults"].as_array().unwrap().last().unwrap();
    assert_eq!(entry["coordinator"]["host"], "kimi-code");
    assert_eq!(entry["coordinator"]["host_by"], "markers");
    assert_eq!(entry["coordinator"]["source"], "inferred");
    let scrubbed: Vec<String> = entry["child_env_scrubbed"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect();
    for marker in ["KIMI_CODE_SESSION_ID", "KIMI_CODE_WORKSPACE_ID"] {
        assert!(scrubbed.contains(&marker.to_string()), "{scrubbed:?}");
    }
    for kept in ["KIMI_API_KEY", "KIMI_CODE_HOME"] {
        assert!(
            !scrubbed.contains(&kept.to_string()),
            "{kept} must not be scrubbed: {scrubbed:?}"
        );
    }
}

#[test]
fn kimi_detach_uses_kimi_notice_and_keeps_compact_hint() {
    let e = setup("kimidetach");
    let o = e.consult(
        &["--detach", "--reply-name", "kimi-detach"],
        &[("C3_HOST", "kimi-code")],
    );
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(
        stderr.contains("waiting rule (Kimi Code):"),
        "expected Kimi waiting notice on stderr: {stderr}"
    );
    assert!(
        stderr.contains("automatic completion notification"),
        "expected Kimi background notification guidance: {stderr}"
    );
    assert!(
        !stderr.contains("waiting rule (Antigravity):")
            && !stderr.contains("NotificationTimeoutSeconds")
            && !stderr.contains("ScheduleWakeup"),
        "Kimi notice must not borrow another host's waiting mechanism: {stderr}"
    );
    assert!(
        stderr.contains("compact now (wave boundary):"),
        "Kimi supports /compact and must keep the wave-boundary hint: {stderr}"
    );
}

#[test]
fn codex_detach_prints_a_reconnect_command_and_skips_claude_hints() {
    let e = setup("codex-detach");
    let o = e.consult(&["--detach"], &[("C3_HOST", "codex")]);
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let stdout = String::from_utf8_lossy(&o.stdout);
    let come_back = stdout
        .lines()
        .find(|line| line.starts_with("come back"))
        .unwrap();
    assert!(
        come_back.contains("c3 consult --task t --status --id "),
        "{come_back}"
    );
    assert!(come_back.contains("--wait --id "), "{come_back}");
    assert!(
        come_back.contains(" [--wait-timeout-sec <s>]"),
        "{come_back}"
    );
    assert!(stderr.contains("waiting rule (Codex CLI):"), "{stderr}");
    assert!(stderr.contains("--wait-timeout-sec"), "{stderr}");
    assert!(
        !stderr.contains("ScheduleWakeup") && !stderr.contains("/compact"),
        "{stderr}"
    );
}

/// (zcode host) The session of a Z Code coordinator: the host read from its markers, and only the
/// session's identity scrubbed - the `ZCODE_` prefix and the two names Z Code spells the Claude
/// Code way - while the Z.ai provider's own key is the operator's and survives.
#[test]
fn zcode_markers_record_host_and_scrub_only_session_identity() {
    let e = setup("zcodehost");
    let o = e.consult(
        &["--reply-name", "zcode-host"],
        &[
            ("ZCODE_SESSION_ID", "session-marker"),
            ("ZCODE_PROJECT_DIR", "workspace-marker"),
            ("CLAUDE_PROJECT_DIR", "workspace-marker"),
            ("CLAUDE_SESSION_ID", "session-marker"),
            ("ZCODE_HTTP_PROXY", "proxy-marker"),
            ("ZAI_API_KEY", "kept-provider-setting"),
            // (0.2.16, W1-3) the operator's Z Code settings under the swept prefix
            ("ZCODE_DATA_BASE_DIR", "C:\\kept-zcode-data"),
            ("ZCODE_CREDENTIAL_SECRET_FILE", "C:\\kept-zcode-secret-file"),
        ],
    );
    let t = text(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    let p = e.repo.join(".collab").join("t").join("sessions.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    let entry = v["codex"]["consults"].as_array().unwrap().last().unwrap();
    assert_eq!(entry["coordinator"]["host"], "zcode");
    assert_eq!(entry["coordinator"]["host_by"], "markers");
    assert_eq!(entry["coordinator"]["source"], "inferred");
    let scrubbed: Vec<String> = entry["child_env_scrubbed"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect();
    for marker in [
        "ZCODE_SESSION_ID",
        "ZCODE_PROJECT_DIR",
        "ZCODE_HTTP_PROXY",
        "CLAUDE_PROJECT_DIR",
        "CLAUDE_SESSION_ID",
    ] {
        assert!(scrubbed.contains(&marker.to_string()), "{scrubbed:?}");
    }
    assert!(
        !scrubbed.contains(&"ZAI_API_KEY".to_string()),
        "ZAI_API_KEY must not be scrubbed: {scrubbed:?}"
    );
    for kept in ["ZCODE_DATA_BASE_DIR", "ZCODE_CREDENTIAL_SECRET_FILE"] {
        assert!(
            !scrubbed.contains(&kept.to_string()),
            "{kept} is the operator's setting: {scrubbed:?}"
        );
    }
    // names only: no seeded value reaches the console
    assert!(!t.contains("-marker"), "{t}");
}

/// (grok host) A Grok session's exact marker names record `grok` and are scrubbed. Operator
/// settings and the API key stay, and no seeded value is printed.
#[test]
fn grok_markers_record_host_and_scrub_only_session_identity() {
    let e = setup("grokhost");
    let o = e.consult(
        &["--reply-name", "grok1"],
        &[
            ("GROK_SESSION_ID", "sess-grok-marker"),
            ("GROK_AGENT", "1"),
            ("GROK_WORKSPACE_ROOT", "C:\\work"),
            ("GROK_HOOK_EVENT", "SessionStart"),
            ("GROK_HOOK_NAME", "c3"),
            ("GROK_SANDBOX", "keep-sandbox"),
            ("GROK_PLUGIN_ROOT", "keep-plugin"),
            ("XAI_API_KEY", "keep-key"),
        ],
    );
    let t = text(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    assert!(!t.contains("sess-grok-marker"), "{t}");
    assert!(!t.contains("keep-key"), "{t}");
    assert!(!t.contains("keep-sandbox"), "{t}");
    let p = e.repo.join(".collab").join("t").join("sessions.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    let entry = v["codex"]["consults"].as_array().unwrap().last().unwrap();
    assert_eq!(entry["coordinator"]["host"], "grok");
    assert_eq!(entry["coordinator"]["host_by"], "markers");
    assert_eq!(entry["coordinator"]["source"], "inferred");
    let scrubbed: Vec<String> = entry["child_env_scrubbed"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect();
    for name in [
        "GROK_SESSION_ID",
        "GROK_AGENT",
        "GROK_WORKSPACE_ROOT",
        "GROK_HOOK_EVENT",
        "GROK_HOOK_NAME",
    ] {
        assert!(
            scrubbed.iter().any(|s| s == name),
            "{name} missing: {scrubbed:?}"
        );
    }
    for name in ["GROK_SANDBOX", "GROK_PLUGIN_ROOT", "XAI_API_KEY"] {
        assert!(
            !scrubbed.iter().any(|s| s == name),
            "{name} must survive: {scrubbed:?}"
        );
    }
}

#[test]
fn grok_detach_uses_grok_notice_and_skips_compact_hint() {
    let e = setup("grokdetach");
    let o = e.consult(&["--detach", "--reply-name", "d1"], &[("C3_HOST", "grok")]);
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(
        stderr.contains("waiting rule (Grok):"),
        "expected grok waiting notice on stderr: {stderr}"
    );
    assert!(
        !stderr.contains("compact now (wave boundary):"),
        "grok must not print R30 /compact hint: {stderr}"
    );
    assert!(
        !stderr.contains("ScheduleWakeup"),
        "grok must not print ScheduleWakeup notice: {stderr}"
    );
}

/// (vibe host) A Vibe session's exact marker names record `vibe` and are scrubbed. The operator's
/// `VIBE_*` config overrides, the credential and the log settings stay, and no seeded value is
/// printed.
#[test]
fn vibe_markers_record_host_and_scrub_only_session_identity() {
    let e = setup("vibehost");
    let o = e.consult(
        &["--reply-name", "vibe1"],
        &[
            ("VIBE_SESSION", "1"),
            ("VIBE_APP_SERVER_BIN", "app-server-bin-marker"),
            ("VIBE_APP_SERVER_CMD", "app-server-cmd-marker"),
            ("VIBE_APP_SERVER_CWD", "C:\\app"),
            ("VIBE_INVOCATION_BIN", "invocation-marker"),
            ("VIBE_SETUP_ENTRYPOINT", "setup-marker"),
            ("VIBE_HOME", "keep-home"),
            ("VIBE_TOKEN_STORE", "keep-token-store"),
            ("VIBE_ACTIVE_MODEL", "keep-model"),
            ("MISTRAL_API_KEY", "keep-key"),
            ("LOG_LEVEL", "keep-log-level"),
        ],
    );
    let t = text(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    assert!(!t.contains("app-server-bin-marker"), "{t}");
    assert!(!t.contains("invocation-marker"), "{t}");
    assert!(!t.contains("setup-marker"), "{t}");
    assert!(!t.contains("keep-key"), "{t}");
    assert!(!t.contains("keep-home"), "{t}");
    let p = e.repo.join(".collab").join("t").join("sessions.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    let entry = v["codex"]["consults"].as_array().unwrap().last().unwrap();
    assert_eq!(entry["coordinator"]["host"], "vibe");
    assert_eq!(entry["coordinator"]["host_by"], "markers");
    assert_eq!(entry["coordinator"]["source"], "inferred");
    let scrubbed: Vec<String> = entry["child_env_scrubbed"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect();
    for name in [
        "VIBE_SESSION",
        "VIBE_APP_SERVER_BIN",
        "VIBE_APP_SERVER_CMD",
        "VIBE_APP_SERVER_CWD",
        "VIBE_INVOCATION_BIN",
        "VIBE_SETUP_ENTRYPOINT",
    ] {
        assert!(
            scrubbed.iter().any(|s| s == name),
            "{name} missing: {scrubbed:?}"
        );
    }
    for name in [
        "VIBE_HOME",
        "VIBE_TOKEN_STORE",
        "VIBE_ACTIVE_MODEL",
        "MISTRAL_API_KEY",
        "LOG_LEVEL",
    ] {
        assert!(
            !scrubbed.iter().any(|s| s == name),
            "{name} must survive: {scrubbed:?}"
        );
    }
}

/// (vibe host) `--detach` under Vibe: its own waiting notice - a detached child survives the
/// launching command (measured on Windows: breakaway denied, the kill-on-close Job stays open)
/// but is not a session background process, so nothing wakes on its end - and no R30 `/compact`
/// hint (Vibe's session_start never re-fires after compaction).
#[test]
fn vibe_detach_uses_vibe_notice_and_skips_compact_hint() {
    let e = setup("vibedetach");
    let o = e.consult(
        &["--detach", "--reply-name", "vibe-detach"],
        &[("C3_HOST", "vibe")],
    );
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(
        stderr.contains("waiting rule (Vibe):"),
        "expected vibe waiting notice on stderr: {stderr}"
    );
    assert!(
        stderr.contains("background = true") && stderr.contains("without --detach"),
        "expected the Vibe waiting guidance: {stderr}"
    );
    assert!(
        !stderr.contains("compact now (wave boundary):"),
        "vibe must not print R30 /compact hint: {stderr}"
    );
    assert!(
        !stderr.contains("ScheduleWakeup"),
        "vibe must not print ScheduleWakeup notice: {stderr}"
    );
}

/// (mcode host) A MiniMax Code session's exact marker names record `mcode` and are scrubbed. The
/// operator's credentials, data directory and region stay, and no seeded value is printed.
#[test]
fn mcode_markers_record_host_and_scrub_only_session_identity() {
    let e = setup("mcodehost");
    let o = e.consult(
        &["--reply-name", "mcode1"],
        &[
            (
                "__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE",
                "runtime-exe-marker",
            ),
            (
                "__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT",
                "broker-endpoint-marker",
            ),
            (
                "__MAVIS_MCODE_TOOLS_BROKER_CAPABILITY_FILE",
                "capability-file-marker",
            ),
            ("__MAVIS_MCODE_TOOLS_CONFIG_DIR", "config-dir-marker"),
            ("__MAVIS_MCODE_TOOLS_REGION", "en"),
            ("__MAVIS_MCODE_TOOLS_EXTRA_HEADERS", "extra-headers-marker"),
            ("__MAVIS_RUNTIME_MANAGED", "managed-marker"),
            ("MCODE_AUTH_PROVIDER", "shared-broker"),
            ("MCODE_AUTH_BROKER_ENDPOINT", "auth-broker-endpoint-marker"),
            (
                "MCODE_AUTH_BROKER_CAPABILITY_FILE",
                "auth-capability-file-marker",
            ),
            ("MCODE_CONFIG_DIR", "config-dir-marker"),
            ("MCODE_REGION", "en"),
            ("MCODE_EXTRA_HEADERS", "extra-headers-marker"),
            ("MINIMAX_API_KEY", "keep-minimax-key"),
            ("MINIMAX_DATA_DIR", "keep-data-dir"),
            ("MAVIS_DATA_DIR", "keep-mavis-data-dir"),
            ("MCODE_PROVIDER_API_KEY", "keep-provider-key"),
            // (0.2.16, W1-9) a parent MiniMax session's internal state, its credential included
            ("__MAVIS_PARENT_ACCESS_TOKEN", "dummy-parent-token-marker"),
            ("__MAVIS_RUNTIME_SESSION_ID", "runtime-session-marker"),
        ],
    );
    let t = text(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    for leaked in [
        "dummy-parent-token-marker",
        "runtime-session-marker",
        "runtime-exe-marker",
        "broker-endpoint-marker",
        "capability-file-marker",
        "config-dir-marker",
        "extra-headers-marker",
        "managed-marker",
        "auth-broker-endpoint-marker",
        "auth-capability-file-marker",
        "keep-minimax-key",
        "keep-data-dir",
        "keep-mavis-data-dir",
        "keep-provider-key",
    ] {
        assert!(!t.contains(leaked), "{leaked} leaked: {t}");
    }
    let p = e.repo.join(".collab").join("t").join("sessions.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    let entry = v["codex"]["consults"].as_array().unwrap().last().unwrap();
    assert_eq!(entry["coordinator"]["host"], "mcode");
    assert_eq!(entry["coordinator"]["host_by"], "markers");
    assert_eq!(entry["coordinator"]["source"], "inferred");
    let scrubbed: Vec<String> = entry["child_env_scrubbed"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect();
    for name in [
        "__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE",
        "__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT",
        "__MAVIS_MCODE_TOOLS_BROKER_CAPABILITY_FILE",
        "__MAVIS_MCODE_TOOLS_CONFIG_DIR",
        "__MAVIS_MCODE_TOOLS_REGION",
        "__MAVIS_MCODE_TOOLS_EXTRA_HEADERS",
        "__MAVIS_RUNTIME_MANAGED",
        "MCODE_AUTH_PROVIDER",
        "MCODE_AUTH_BROKER_ENDPOINT",
        "MCODE_AUTH_BROKER_CAPABILITY_FILE",
        "MCODE_CONFIG_DIR",
        "MCODE_REGION",
        "MCODE_EXTRA_HEADERS",
        "__MAVIS_PARENT_ACCESS_TOKEN",
        "__MAVIS_RUNTIME_SESSION_ID",
    ] {
        assert!(
            scrubbed.iter().any(|s| s == name),
            "{name} missing: {scrubbed:?}"
        );
    }
    for name in [
        "MINIMAX_API_KEY",
        "MINIMAX_DATA_DIR",
        "MAVIS_DATA_DIR",
        "MCODE_PROVIDER_API_KEY",
    ] {
        assert!(
            !scrubbed.iter().any(|s| s == name),
            "{name} must survive: {scrubbed:?}"
        );
    }
}

/// (mcode host) `--detach` under MiniMax Code: its own waiting notice - a detached child survives
/// the launching command (measured on Windows: breakaway succeeds and the shell tool's process
/// tree is not killed when the command returns) but is not a background task, so nothing wakes on
/// its end - and no R30 `/compact` hint (a SessionStart re-fire after compaction is not
/// documented).
#[test]
fn mcode_detach_uses_mcode_notice_and_skips_compact_hint() {
    let e = setup("mcodedetach");
    let o = e.consult(
        &["--detach", "--reply-name", "mcode-detach"],
        &[("C3_HOST", "mcode")],
    );
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(
        stderr.contains("waiting rule (MiniMax Code):"),
        "expected the MiniMax Code waiting notice on stderr: {stderr}"
    );
    assert!(
        stderr.contains("background shell task") && stderr.contains("without --detach"),
        "expected the measured MiniMax Code waiting guidance: {stderr}"
    );
    assert!(
        !stderr.contains("compact now (wave boundary):"),
        "mcode must not print R30 /compact hint: {stderr}"
    );
    assert!(
        !stderr.contains("ScheduleWakeup"),
        "mcode must not print ScheduleWakeup notice: {stderr}"
    );
}

/// (zcode host) `--detach` under Z Code: its own waiting notice - a detached child OUTLIVES the
/// command that started it and ends with the Z Code app, so the wait is `--status` or `--wait` as
/// a background command - with the wave-boundary hint kept (Z Code has `/compact`) and no other
/// host's waiting means borrowed.
#[test]
fn zcode_detach_uses_zcode_notice_and_keeps_compact_hint() {
    let e = setup("zcodedetach");
    let o = e.consult(
        &["--detach", "--reply-name", "zcode-detach"],
        &[("C3_HOST", "zcode")],
    );
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(
        stderr.contains("waiting rule (Z Code):"),
        "expected the Z Code waiting notice on stderr: {stderr}"
    );
    assert!(
        stderr.contains("outlives this command")
            && stderr.contains("--wait as a background command"),
        "expected the measured Z Code waiting guidance: {stderr}"
    );
    assert!(
        !stderr.contains("waiting rule (Antigravity):")
            && !stderr.contains("waiting rule (Kimi Code):")
            && !stderr.contains("NotificationTimeoutSeconds")
            && !stderr.contains("ScheduleWakeup")
            && !stderr.contains("run_command"),
        "Z Code notice must not borrow another host's waiting mechanism: {stderr}"
    );
    assert!(
        stderr.contains("compact now (wave boundary):"),
        "Z Code has /compact and must keep the wave-boundary hint: {stderr}"
    );
}
