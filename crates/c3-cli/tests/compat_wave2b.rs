//! (wave 2b of the compatibility track) The pre-0.6 parity gaps the RC2 triage found, end to end
//! through the real `c3` binary against a fake codex `.cmd` launcher - the Rust mirror of the
//! plugin's harness checks:
//!
//! - fixes28b TESTMODE D10: the test-mode line on the console and once in `warnings[]` (a dry run
//!   too), and no `CODEX_CONSULT_TEST_*` variable in the engine child or a launcher probe;
//! - fixes28b CONTEXT / engines RUN argv: a batch launcher gets a plain argument as it is
//!   (`-c k=v`, not `-c "k=v"`), a quoted one with every `"` doubled;
//! - fixes27c HEALTH D7, fixes28b HEALTH D13, fixes28c JOURNAL D10: the machine-wide health
//!   journal at a failed commit, the retry after it, an orphan replayed by the next run, a torn
//!   line moved to `<journal>.bad`;
//! - pending (e): a registration failure's outcome is not overwritten by `codex exit 1`;
//! - fixes27c KICK D2: a kick during the timeout continuation cancels it, the timeout outcome
//!   stays;
//! - fixes27c STREAM D6: a stall cut names the open tool call;
//! - companions REQUIRE / ROLE D8: `--require` on a single run, the role and topic slugs;
//! - host EXPLAIN / HOOK: `--explain`, `--task` required otherwise, the hook's pointer line.
//!
//! (wave 2e, Astra's review of wave 2b) F11-2/F11-3: a single run's `--require` sees the
//! `--engine-exe` launcher and the full roster's plan routes; F11-4: the hook's default pointer
//! command parses and runs in Windows PowerShell (and pwsh); F11-5: an agy tool step suspends the
//! stall cut (2 x stall) and a stall names it - against a fake agy `.cmd` (the plugin's
//! `fake-agy.cmd` shape), with every real `agy` taken off PATH.
//!
//! Nothing reaches a real provider or intake. Windows only (the fake codex is a `.cmd` wrapper
//! around a PowerShell script, as the plugin's `fake-codex3.cmd`).
#![cfg(windows)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

fn c3_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_c3"))
}

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!("c3-w2b-{tag}-{}-{nanos}", std::process::id()));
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

/// A trimmed fake-codex3: `--version`, `login status`, and an exec turn. `FAKE_CODEX_LOG` gets the
/// raw `%*` text; `FAKE_CODEX_ENV_DUMP=<dir>` gets `<kind>-<pid>.env` with the names of the
/// CODEX_* variables the process inherited; `FAKE_CODEX_HANG=1` hangs a new turn after
/// `thread.started`, `FAKE_CODEX_HANG_RESUME=1` hangs a `resume` turn; `FAKE_CODEX_TOOL_OPEN=1`
/// opens a command_execution item (item_9) and hangs; `FAKE_CODEX_TOUCH=<abs path>` appends a line
/// to that file during the turn (a bound input changing while codex reads it); otherwise
/// `FAKE_CODEX_REPLY` is copied to the `-o` file.
const FAKE_PS1: &str = r#"$ErrorActionPreference = 'Stop'
$raw = [string]$env:FAKE_CODEX_ARGS
if ($env:FAKE_CODEX_ENV_DUMP) {
    $kind = $(if ($raw -match '--version') { 'version' } elseif ($raw -match '^\s*login\s+status(\s|$)') { 'login' } else { 'exec' })
    $names = @(Get-ChildItem env: | Where-Object { $_.Name -like 'CODEX_*' } | Sort-Object Name | ForEach-Object { $_.Name })
    [IO.File]::WriteAllText((Join-Path $env:FAKE_CODEX_ENV_DUMP "$kind-$PID.env"), (($names -join "`n") + "`n"))
}
if ($raw -match '--version') { Write-Output 'codex-cli 0.155.1-fake'; exit 0 }
if ($raw -match '^\s*login\s+status(\s|$)') { [Console]::Error.WriteLine('Logged in using ChatGPT'); exit 0 }
if ($env:FAKE_CODEX_LOG) { [IO.File]::AppendAllText($env:FAKE_CODEX_LOG, "ARGS: $raw`n") }
$o = $null
if ($raw -match '(?:^| )-o (?:"([^"]+)"|(\S+))') { $o = $(if ($Matches[1]) { $Matches[1] } else { $Matches[2] }) }
$null = [Console]::In.ReadToEnd()
$isResume = ($raw -match ' resume ')
$tid = [guid]::NewGuid().ToString()
[Console]::Out.Write("{""type"":""thread.started"",""thread_id"":""$tid""}`n")
[Console]::Out.Write("{""type"":""turn.started""}`n")
[Console]::Out.Flush()
if ($env:FAKE_CODEX_TOOL_OPEN -eq '1') {
    [Console]::Out.Write("{""type"":""item.started"",""item"":{""id"":""item_9"",""type"":""command_execution"",""command"":""long build"",""status"":""in_progress""}}`n")
    [Console]::Out.Flush()
    Start-Sleep -Seconds 60
}
if ($env:FAKE_CODEX_HANG -eq '1' -and -not $isResume) { Start-Sleep -Seconds 60 }
if ($env:FAKE_CODEX_HANG_RESUME -eq '1' -and $isResume) { Start-Sleep -Seconds 60 }
if ($env:FAKE_CODEX_TOUCH) { [IO.File]::AppendAllText([string]$env:FAKE_CODEX_TOUCH, "touched`n") }
if ($o -and $env:FAKE_CODEX_REPLY) { [IO.File]::Copy($env:FAKE_CODEX_REPLY, $o, $true) }
[Console]::Out.Write("{""type"":""turn.completed"",""usage"":{""input_tokens"":1000,""cached_input_tokens"":200,""cache_write_input_tokens"":0,""output_tokens"":300,""reasoning_output_tokens"":40}}`n")
exit 0
"#;

const ADVISE: &str = r#"{"schema_version":"1","verdict":"ADVISE","verdict_reason":"r","reply_markdown":"m","findings":[],"prior_findings":[],"unproven":[],"first_run_checklist":[]}"#;

const CODEX_TOML: &str = "model = \"gpt-5.1\"\n\n[model_providers.ZAI]\nbase_url = \"https://api.z.ai/api/v1\"\nenv_key = \"RT_ZAI_KEY\"\nwire_api = \"responses\"\n";

const TEST_MODE_LINE: &str = "test mode is ON: test hooks are honoured";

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
    /// A `c3` command in the repo with only this test's switches (no inherited bridge, fake or C3
    /// variable), telemetry off, no health file unless `env` names one.
    fn cmd(&self, args: &[&str], env: &[(&str, &str)]) -> Command {
        let mut cmd = Command::new(c3_bin());
        for (k, _) in std::env::vars() {
            if k.starts_with("CODEX_CONSULT_")
                || k.starts_with("FAKE_")
                || k.starts_with("C3_")
                || k == "CLAUDE_PLUGIN_ROOT"
            {
                cmd.env_remove(&k);
            }
        }
        cmd.current_dir(&self.repo)
            // (coordinator model) never the developer's Claude Code session journal
            .env_remove("CLAUDE_CODE_SESSION_ID")
            .env("CODEX_HOME", &self.home)
            .env("HOME", self.work.join("userhome"))
            .env("USERPROFILE", self.work.join("userhome"))
            // (idle-compact) never the developer's Claude Code settings, which `c3 hook` may write
            .env("CLAUDE_CONFIG_DIR", self.work.join("claude-config"))
            .env("RT_ZAI_KEY", "zai-test-key")
            .env("CODEX_CONSULT_EXE", &self.fake)
            .env("CODEX_CONSULT_ROSTER", "none")
            .env("CODEX_CONSULT_HEALTH", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_TELEMETRY_HUB", "http://127.0.0.1:9/T")
            .env("C3_PRIORS", "off")
            // (wave 11) these tests do not exercise the self-update check; keep `c3 hook` offline
            // and its output byte-identical.
            .env("C3_UPDATE_CHECK", "off")
            .env("FAKE_CODEX_REPLY", &self.reply);
        for (k, v) in env {
            if v.is_empty() {
                cmd.env_remove(k);
            } else {
                cmd.env(k, v);
            }
        }
        cmd.args(args);
        cmd
    }

    fn c3(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        self.cmd(args, env).output().expect("run c3")
    }

    fn consult(&self, extra: &[&str], env: &[(&str, &str)]) -> Output {
        let mut args = vec!["consult", "--task", "t", "--prompt", "x"];
        args.extend_from_slice(extra);
        self.c3(&args, env)
    }

    fn ledger(&self) -> Vec<Value> {
        let p = self.repo.join(".collab").join("t").join("sessions.json");
        let v: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        v["codex"]["consults"].as_array().unwrap().clone()
    }

    fn last(&self) -> Value {
        self.ledger().last().cloned().unwrap()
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

fn warnings(e: &Value) -> Vec<String> {
    e["warnings"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn count_lines(t: &str, line: &str) -> usize {
    t.lines().filter(|l| *l == line).count()
}

// ------------------------------------------------------------------ TESTMODE (fixes28b D10)

#[test]
fn test_mode_is_said_and_never_handed_to_an_engine_child() {
    let e = setup("testmode");
    let dump = e.work.join("dump");
    std::fs::create_dir_all(&dump).unwrap();
    let d = dump.to_string_lossy().to_string();
    let x = e.consult(
        &["--reply-name", "tm"],
        &[
            ("CODEX_CONSULT_TEST_MODE", "1"),
            ("CODEX_CONSULT_TEST_XYZ", "x"),
            ("FAKE_CODEX_ENV_DUMP", &d),
        ],
    );
    let t = text(&x);
    assert_eq!(x.status.code(), Some(0), "{t}");
    assert_eq!(
        count_lines(&t, &format!("WARNING: {TEST_MODE_LINE}")),
        1,
        "{t}"
    );
    let w = warnings(&e.last());
    assert_eq!(
        w.iter().filter(|s| *s == TEST_MODE_LINE).count(),
        1,
        "{w:?}"
    );
    // the engine child and the launcher probes saw no CODEX_CONSULT_TEST_* variable
    let mut kinds: Vec<String> = Vec::new();
    for f in std::fs::read_dir(&dump).unwrap().flatten() {
        let name = f.file_name().to_string_lossy().to_string();
        kinds.push(name.split('-').next().unwrap_or("").to_string());
        let body = std::fs::read_to_string(f.path()).unwrap();
        assert!(
            !body
                .lines()
                .any(|l| l.to_ascii_uppercase().starts_with("CODEX_CONSULT_TEST_")),
            "{name}: {body}"
        );
        // the bridge's own other variables are kept (the fake's launcher override)
        assert!(
            body.lines().any(|l| l == "CODEX_CONSULT_EXE"),
            "{name}: {body}"
        );
    }
    assert!(kinds.iter().any(|k| k == "exec"), "{kinds:?}");
    assert!(
        kinds.iter().any(|k| k == "version" || k == "login"),
        "{kinds:?}"
    );

    // without test mode: no such line
    let y = e.consult(&["--reply-name", "tm0"], &[]);
    let ty = text(&y);
    assert_eq!(y.status.code(), Some(0), "{ty}");
    assert!(!ty.contains("test mode is ON"), "{ty}");
    assert!(!warnings(&e.last()).iter().any(|s| s == TEST_MODE_LINE));

    // a dry run says it once and its preview's warnings[] holds it
    let z = e.consult(
        &["--reply-name", "tm1", "--dry-run"],
        &[("CODEX_CONSULT_TEST_MODE", "1")],
    );
    let tz = text(&z);
    assert_eq!(z.status.code(), Some(0), "{tz}");
    assert_eq!(
        count_lines(&tz, &format!("WARNING: {TEST_MODE_LINE}")),
        1,
        "{tz}"
    );
    assert!(tz.contains(&format!("\"{TEST_MODE_LINE}\"")), "{tz}");
}

// ------------------------------------------------------------------ the launcher quoting

#[test]
fn a_batch_launcher_gets_plain_arguments_as_they_are() {
    let e = setup("quoting");
    let log = e.work.join("fake.log");
    let l = log.to_string_lossy().to_string();
    let x = e.consult(
        &[
            "--reply-name",
            "q",
            "--codex-config",
            "foo_plain=256000",
            "--codex-config",
            "foo_text=\"a b\"",
        ],
        &[("FAKE_CODEX_LOG", &l)],
    );
    assert_eq!(x.status.code(), Some(0), "{}", text(&x));
    let raw = std::fs::read_to_string(&log).unwrap();
    // `=` alone keeps an argument plain (Rust std would send `-c "foo_plain=256000"`)
    assert!(raw.contains(" -c foo_plain=256000 "), "{raw}");
    // spaces and quotes: quoted, every `"` doubled (the plugin's ConvertTo-ProcArg form)
    assert!(raw.contains(" -c \"foo_text=\"\"a b\"\"\" "), "{raw}");
    // the model override is a plain `-c` pair too
    assert!(!raw.contains("\"-c\""), "{raw}");
}

// ------------------------------------------------------------------ the health journal

fn health_text(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

fn health_endpoints(p: &Path) -> Vec<Value> {
    let t = health_text(p);
    let v: Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).unwrap_or(Value::Null);
    v["endpoints"].as_array().cloned().unwrap_or_default()
}

#[test]
fn the_health_journal_at_a_failed_commit_and_the_retry_after_it() {
    let e = setup("journal");
    let hp = e.work.join("health.json");
    let h = hp.to_string_lossy().to_string();
    let x = e.consult(
        &["--reply-name", "hr"],
        &[
            ("CODEX_CONSULT_HEALTH", &h),
            ("CODEX_CONSULT_TEST_MODE", "1"),
            ("CODEX_CONSULT_TEST_HEALTH_FAIL_FIRST", "1"),
        ],
    );
    let t = text(&x);
    assert_eq!(x.status.code(), Some(0), "{t}");
    let want = "machine-wide health not updated at the commit (lock timeout (test hook CODEX_CONSULT_TEST_HEALTH_FAIL_FIRST)); the record is kept in the journal; a retry follows the commit";
    assert!(warnings(&e.last()).iter().any(|w| w == want), "{t}");
    assert!(
        t.lines().any(|l| l
            == "health     : machine-wide health updated by the retry after the commit (the journal applied)"),
        "{t}"
    );
    assert_eq!(health_endpoints(&hp).len(), 1, "{}", health_text(&hp));
    let jp = e.work.join("health.json.journal");
    assert!(health_text(&jp).trim().is_empty(), "{}", health_text(&jp));
}

#[test]
fn an_orphan_is_replayed_and_a_torn_line_kept_aside() {
    let e = setup("orphan");
    let hp = e.work.join("health.json");
    let jp = e.work.join("health.json.journal");
    let now = chrono::Utc::now()
        .format("%Y-%m-%dT%H:%M:%S+00:00")
        .to_string();
    // the plugin's own journal line (ConvertTo-Json -Compress of its record), then a torn append
    let orphan = format!(
        r#"{{"endpoint":"fp-crash","class":"quota","kind":"","until":null,"retry_after":null,"repo":"C:\\repo-died","when":"{now}","message":"m"}}"#
    );
    let torn = r#"{"endpoint":"fp-x","cl"#;
    std::fs::write(&jp, format!("{orphan}\n{torn}\n")).unwrap();
    let h = hp.to_string_lossy().to_string();
    let x = e.consult(&["--reply-name", "jr"], &[("CODEX_CONSULT_HEALTH", &h)]);
    let t = text(&x);
    assert_eq!(x.status.code(), Some(0), "{t}");
    let eps = health_endpoints(&hp);
    assert_eq!(
        eps.iter().filter(|v| v["endpoint"] == "fp-crash").count(),
        1,
        "{}",
        health_text(&hp)
    );
    assert_eq!(std::fs::metadata(&jp).unwrap().len(), 0);
    let bad = health_text(&e.work.join("health.json.journal.bad"));
    let bl: Vec<&str> = bad.lines().collect();
    assert_eq!(bl.len(), 1, "{bad}");
    assert!(bl[0].ends_with(&format!("\t{torn}")), "{bad}");
    let want = format!(
        "health journal: 1 unreadable line(s) kept in {}.bad",
        jp.display()
    );
    assert!(warnings(&e.last()).contains(&want), "{t}");
    assert!(t.contains(&want), "{t}");
}

#[test]
fn a_missing_health_directory_is_named_and_the_journal_too() {
    let e = setup("nodir");
    let missing = e.work.join("no-such-dir").join("health.json");
    let m = missing.to_string_lossy().to_string();
    let x = e.consult(&["--reply-name", "hm"], &[("CODEX_CONSULT_HEALTH", &m)]);
    let t = text(&x);
    assert_eq!(x.status.code(), Some(0), "{t}");
    let cause = format!(
        "the directory {} does not exist",
        missing.parent().unwrap().display()
    );
    let w = warnings(&e.last());
    let at_commit: Vec<&String> = w
        .iter()
        .filter(|s| {
            s.starts_with(&format!(
                "machine-wide health not updated at the commit ({cause}); the journal could not be written ("
            )) && s.ends_with("); a retry follows the commit")
        })
        .collect();
    assert_eq!(at_commit.len(), 1, "{w:?}");
    let line = format!(
        "warning    : machine-wide health not updated by the retry after the commit ({cause})"
    );
    assert!(t.lines().any(|l| l == line), "{t}");
}

// ------------------------------------------------------------------ pending (e)

#[test]
fn a_registration_failure_keeps_its_outcome() {
    let e = setup("register");
    let x = e.consult(
        &["--reply-name", "inj"],
        &[
            ("CODEX_CONSULT_TEST_MODE", "1"),
            ("CODEX_CONSULT_TEST_REGISTER_FAIL", "1"),
            ("FAKE_CODEX_HANG", "1"),
        ],
    );
    assert_eq!(x.status.code(), Some(1), "{}", text(&x));
    let outcome = e.last()["bridge_outcome"]
        .as_str()
        .unwrap_or("")
        .to_string();
    assert_eq!(
        outcome,
        "failed: could not register the codex process (injected: registration write failed); codex was stopped"
    );
}

// ------------------------------------------------------------------ KICK D2 / STREAM D6

#[test]
fn a_kick_during_the_timeout_continuation_cancels_it() {
    let e = setup("kickcont");
    let mut child = e
        .cmd(
            &[
                "consult",
                "--task",
                "t",
                "--prompt",
                "x",
                "--reply-name",
                "kc",
                "--timeout-sec",
                "4",
                "--continue-sec",
                "60",
                "--stall-sec",
                "0",
            ],
            &[
                ("CODEX_CONSULT_TEST_MODE", "1"),
                ("FAKE_CODEX_HANG", "1"),
                ("FAKE_CODEX_HANG_RESUME", "1"),
            ],
        )
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let reader = std::thread::spawn(move || {
        for l in BufReader::new(stdout).lines().map_while(Result::ok) {
            let _ = tx.send(l);
        }
    });
    // wait until the continuation turn is announced, then give it a moment to start
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut seen = String::new();
    let mut cont = false;
    while Instant::now() < deadline {
        if let Ok(l) = rx.recv_timeout(Duration::from_millis(200)) {
            seen.push_str(&l);
            seen.push('\n');
            if l.contains("one continuation turn on thread") {
                cont = true;
                break;
            }
        }
    }
    assert!(cont, "no continuation announced: {seen}");
    std::thread::sleep(Duration::from_millis(1500));
    let mut kicked = None;
    let kdeadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < kdeadline {
        let k = e.c3(
            &["consult", "--task", "t", "--kick", "--member", "01"],
            &[("CODEX_CONSULT_TEST_MODE", "1")],
        );
        if k.status.code() == Some(0) {
            kicked = Some(text(&k));
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let status = child.wait().unwrap();
    let _ = reader.join();
    assert!(kicked.is_some(), "the kick was never taken: {seen}");
    assert_eq!(status.code(), Some(1));
    let last = e.last();
    assert_eq!(
        last["bridge_outcome"], "failed: timeout after 4 s (process tree killed)",
        "{last}"
    );
    assert!(
        last["timeout_continue"]["outcome"]
            .as_str()
            .unwrap_or("")
            .contains("stopped by the operator (-Kick)"),
        "{}",
        last["timeout_continue"]
    );
    assert_ne!(last["provider_failure"]["class"], "operator");
    assert!(warnings(&last).iter().any(|w| w
        == "kick: the operator stopped the timeout continuation (-Kick); the timeout outcome and its salvage stay"));
}

#[test]
fn a_stall_cut_names_the_open_tool_call() {
    let e = setup("toolcap");
    let x = e.consult(
        &[
            "--reply-name",
            "tc",
            "--stall-sec",
            "3",
            "--continue-sec",
            "0",
        ],
        &[
            ("CODEX_CONSULT_TEST_MODE", "1"),
            ("CODEX_CONSULT_TEST_TOOL_CAP_SEC", "4"),
            ("FAKE_CODEX_TOOL_OPEN", "1"),
        ],
    );
    assert_eq!(x.status.code(), Some(1), "{}", text(&x));
    let last = e.last();
    let o = last["bridge_outcome"].as_str().unwrap_or("");
    let re = regex::Regex::new(r"^failed: stalled after 3 s without an event - no output for \d+ s \(a tool call open for \d+ s: codex command_execution item_9\) \(process tree killed\)$").unwrap();
    assert!(re.is_match(o), "{o}");
    assert_eq!(last["stall"]["seconds"], 3);
}

// ------------------------------------------------------------------ REQUIRE (companions D7/D9)

#[test]
fn require_on_a_single_run() {
    let e = setup("require");
    let roster = e.work.join("roster.json");
    std::fs::write(
        &roster,
        r#"{"roster_version":1,"reviewers":[{"provider":"openai","model":"gpt-5.1"},{"provider":"ZAI","model":"glm-5.3"}]}"#,
    )
    .unwrap();
    let r = roster.to_string_lossy().to_string();
    // a roster walk takes whichever reviewer is available: refused
    let walk = e.consult(
        &["--require", "#2", "--dry-run"],
        &[("CODEX_CONSULT_ROSTER", &r)],
    );
    assert_eq!(walk.status.code(), Some(1), "{}", text(&walk));
    assert!(text(&walk).contains("codex-consult: --require goes with --panel, or with --provider (a single run of a chosen reviewer); a roster walk takes whichever reviewer is available."));
    // the required #2 is out (its key is not set): exit 5, nothing started
    let out = e.consult(
        &["--provider", "openai", "--require", "#2", "--dry-run"],
        &[("CODEX_CONSULT_ROSTER", &r), ("RT_ZAI_KEY", "")],
    );
    let to = text(&out);
    assert_eq!(out.status.code(), Some(5), "{to}");
    assert!(
        to.contains("required reviewer not available (--require, judged like the roster walk): #2 ZAI :: glm-5.3 ("),
        "{to}"
    );
    assert!(
        to.contains("; nothing was started - wait for it, or run without --require (exit 5)."),
        "{to}"
    );
    // available: the dry run says so
    let ok = e.consult(
        &["--provider", "openai", "--require", "#2", "--dry-run"],
        &[("CODEX_CONSULT_ROSTER", &r)],
    );
    let tk = text(&ok);
    assert_eq!(ok.status.code(), Some(0), "{tk}");
    assert!(
        tk.lines()
            .any(|l| l == "required    : #2 available (-Require)"),
        "{tk}"
    );
    // "none" stands alone
    let none = e.consult(
        &["--provider", "openai", "--require", "none,#2", "--dry-run"],
        &[("CODEX_CONSULT_ROSTER", &r)],
    );
    assert_eq!(none.status.code(), Some(1));
    assert!(text(&none).contains("--require none stands alone"));
}

// ------------------------------------------------------------------ wave 2e: F11-2, F11-3, F11-5

/// A fake agy as ONE batch file - the plugin's `tests/fake-agy.ps1` event shapes, without a
/// PowerShell start-up inside the timed turn (the stall cases time a few seconds, and a busy
/// machine can take longer than the stall bound to start PowerShell): `models` lists one model; a
/// turn reads its stdin, prints init and the user step, then - with `FAKE_AGY_TOOL_PINGS=<n>` - an
/// ACTIVE `run_command` tool step 2, about n-1 quiet seconds (`ping -n <n>`) and its DONE; then the
/// result with the ADVISE reply as `structured_output`.
fn fake_agy_cmd() -> String {
    const ID: &str = "6f1c2a52-3b7e-4d5f-9a1b-2c3d4e5f6a7b";
    [
        "@echo off".to_string(),
        "if \"%~1\"==\"models\" goto models".to_string(),
        "more >nul".to_string(),
        // The tool step's tool name (FAKE_AGY_TOOL_NAME, default run_command): the stall tests use a
        // read-only tool so the tree check has nothing to say about them.
        "if not defined FAKE_AGY_TOOL_NAME set FAKE_AGY_TOOL_NAME=run_command".to_string(),
        // The tool step's logged parameters (FAKE_AGY_TOOL_PARAMS, default a command line): (0.2.5
        // R8) recorded only - a step is judged by its tool's name.
        r#"if not defined FAKE_AGY_TOOL_PARAMS set FAKE_AGY_TOOL_PARAMS={"CommandLine":"cargo build"}"#
            .to_string(),
        format!(
            r#"echo {{"event":"init","conversation_id":"{ID}","init":{{"model":"gemini-3.8-flash-high","cwd":"x","tools":["run_command"],"permission_mode":"request-review"}}}}"#
        ),
        format!(
            r#"echo {{"event":"step_update","step_update":{{"conversation_id":"{ID}","step_index":0,"state":"DONE","step_type":"user_input"}}}}"#
        ),
        "if not defined FAKE_AGY_TOOL_PINGS goto result".to_string(),
        format!(
            r#"echo {{"event":"step_update","step_update":{{"conversation_id":"{ID}","step_index":2,"state":"ACTIVE","step_type":"tool","tool_name":"%FAKE_AGY_TOOL_NAME%","tool_info":{{"name":"%FAKE_AGY_TOOL_NAME%","parameters":%FAKE_AGY_TOOL_PARAMS%}}}}}}"#
        ),
        "ping -n %FAKE_AGY_TOOL_PINGS% 127.0.0.1 >nul".to_string(),
        format!(
            r#"echo {{"event":"step_update","step_update":{{"conversation_id":"{ID}","step_index":2,"state":"DONE","step_type":"tool","tool_name":"%FAKE_AGY_TOOL_NAME%"}}}}"#
        ),
        ":result".to_string(),
        // (A1, F11-1) FAKE_AGY_TOUCH=<path>: a file appears during the run, written by the launcher
        // itself with no tool event - who wrote it cannot be told from the log. (0.2.5 R8) A relative
        // path lands in agy's working directory - its throwaway worktree.
        "if defined FAKE_AGY_TOUCH echo touched>\"%FAKE_AGY_TOUCH%\"".to_string(),
        format!(
            r#"echo {{"event":"result","result":{{"conversation_id":"{ID}","status":"SUCCESS","response":"advise","duration_seconds":1.0,"num_turns":1,"structured_output":{ADVISE},"usage":{{"input_tokens":100,"output_tokens":10,"thinking_tokens":0,"cache_read_tokens":0,"total_tokens":110}}}}}}"#
        ),
        "exit /b 0".to_string(),
        ":models".to_string(),
        "echo gemini-3.8-flash-high\tGemini 3.8 Flash High".to_string(),
        "exit /b 0".to_string(),
    ]
    .join("\r\n")
        + "\r\n"
}

impl Env {
    /// The fake agy launcher (`fake-agy.cmd` in the work directory).
    fn fake_agy(&self) -> String {
        let cmd = self.work.join("fake-agy.cmd");
        std::fs::write(&cmd, fake_agy_cmd()).unwrap();
        cmd.to_string_lossy().to_string()
    }
}

/// PATH without every directory that holds an `agy` launcher: normal discovery finds no agy, so
/// only `--engine-exe` can supply one (and the real CLI never answers a test).
fn path_without_agy() -> String {
    let p = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<PathBuf> = std::env::split_paths(&p)
        .filter(|d| {
            !["agy.exe", "agy.cmd", "agy.bat", "agy"]
                .iter()
                .any(|n| d.join(n).is_file())
        })
        .collect();
    std::env::join_paths(dirs)
        .unwrap()
        .to_string_lossy()
        .to_string()
}

// (wave 2e, F11-2 / RC2 case 1) a required agy reviewer whose working launcher comes ONLY through
// --engine-exe: the requirement check uses that launcher (it is not on PATH) - the run succeeds.
#[test]
fn require_on_a_single_run_uses_the_engine_exe_launcher() {
    let e = setup("reqagy");
    let agy = e.fake_agy();
    let roster = e.work.join("roster.json");
    std::fs::write(
        &roster,
        r#"{"roster_version":1,"reviewers":[{"provider":"openai","model":"gpt-5.1"},{"provider":"gemini","engine":"agy","model":"gemini-3.8-flash-high"}]}"#,
    )
    .unwrap();
    let r = roster.to_string_lossy().to_string();
    let path = path_without_agy();
    let x = e.consult(
        &[
            "--provider",
            "gemini",
            "--engine-exe",
            &agy,
            "--require",
            "#2",
            "--reply-name",
            "ra",
        ],
        &[("CODEX_CONSULT_ROSTER", &r), ("PATH", &path)],
    );
    let t = text(&x);
    assert_eq!(x.status.code(), Some(0), "{t}");
    let last = e.last();
    assert_eq!(last["bridge_outcome"], "usable reply", "{t}");
    assert_eq!(last["reviewer"]["engine"], "agy");
    // the same without --engine-exe: no agy anywhere - the required reviewer is out, exit 5
    let y = e.consult(
        &["--provider", "openai", "--require", "#2", "--dry-run"],
        &[("CODEX_CONSULT_ROSTER", &r), ("PATH", &path)],
    );
    let ty = text(&y);
    assert_eq!(y.status.code(), Some(5), "{ty}");
    assert!(
        ty.contains("required reviewer not available (--require, judged like the roster walk): #2 gemini :: gemini-3.8-flash-high [agy] ("),
        "{ty}"
    );
}

// (wave 2e, F11-3 / RC2 case 2) an active usage limit on #3, NOT required, that shares its plan with
// the required #2: the plan is out, so #2 is out - exit 5 naming the plan outage (the requirement
// context keeps the full roster for the plan's routes).
#[test]
fn require_on_a_single_run_sees_a_plan_outage_on_a_sibling_route() {
    let e = setup("reqplan");
    std::fs::write(
        e.home.join("config.toml"),
        format!("{CODEX_TOML}\n[model_providers.ZAIB]\nbase_url = \"https://api.z.ai/api/coding/v1\"\nenv_key = \"RT_ZAI_KEY\"\nwire_api = \"responses\"\n"),
    )
    .unwrap();
    // #3's fingerprint (its identity as a dry run records it)
    let d = e.consult(
        &["--provider", "ZAIB", "--model", "glm-5.3", "--dry-run"],
        &[],
    );
    let td = text(&d);
    assert_eq!(d.status.code(), Some(0), "{td}");
    let fp = regex::Regex::new(r#""provider_fingerprint":\s*"([0-9a-f]+)""#)
        .unwrap()
        .captures(&td)
        .map(|c| c[1].to_string())
        .unwrap_or_else(|| panic!("no fingerprint: {td}"));
    let now = chrono::Utc::now();
    let iso = |t: chrono::DateTime<chrono::Utc>| t.format("%Y-%m-%dT%H:%M:%S+00:00").to_string();
    let hit = iso(now - chrono::Duration::minutes(5));
    let back = iso(now + chrono::Duration::hours(2));
    let other = e.repo.join(".collab").join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(
        other.join("sessions.json"),
        serde_json::json!({"codex": {"consults": [{
            "n": 1, "when": hit, "finished_at": hit,
            "bridge_outcome": "failed: provider error",
            "reviewer": {"provider": "ZAIB", "model": "glm-5.3", "provider_fingerprint": fp},
            "provider_failure": {"class": "quota", "code": "429", "message": "usage limit reached",
                "when": hit, "retry_after": back}
        }]}})
        .to_string(),
    )
    .unwrap();
    let roster = e.work.join("roster.json");
    std::fs::write(
        &roster,
        r#"{"roster_version":1,"reviewers":[{"provider":"openai","model":"gpt-5.1"},{"provider":"ZAI","model":"glm-5.3","plan":"zai"},{"provider":"ZAIB","model":"glm-5.3","plan":"zai"}]}"#,
    )
    .unwrap();
    let r = roster.to_string_lossy().to_string();
    let x = e.consult(
        &["--provider", "openai", "--require", "#2", "--dry-run"],
        &[("CODEX_CONSULT_ROSTER", &r)],
    );
    let t = text(&x);
    assert_eq!(x.status.code(), Some(5), "{t}");
    assert!(
        t.contains("required reviewer not available (--require, judged like the roster walk): #2 ZAI :: glm-5.3 (plan zai (usage limit on ZAIB until "),
        "{t}"
    );
    assert!(t.contains("; back "), "{t}");
    // the sibling's own route is not required: requiring #1 alone still runs
    let ok = e.consult(
        &["--provider", "openai", "--require", "#1", "--dry-run"],
        &[("CODEX_CONSULT_ROSTER", &r)],
    );
    assert_eq!(ok.status.code(), Some(0), "{}", text(&ok));
}

/// An agy run of the fake under `--stall-sec 3` whose tool step 2 stays quiet for `pings` - 1
/// seconds.
fn agy_quiet_tool_run(e: &Env, tag: &str, pings: &str) -> Output {
    let agy = e.fake_agy();
    let path = path_without_agy();
    e.consult(
        &[
            "--provider",
            "gemini",
            "--engine",
            "agy",
            "--model",
            "gemini-3.8-flash-high",
            "--engine-exe",
            &agy,
            "--reply-name",
            tag,
            "--stall-sec",
            "3",
            "--continue-sec",
            "0",
        ],
        &[
            ("PATH", &path),
            ("FAKE_AGY_TOOL_PINGS", pings),
            // A read-only tool: the stall mechanic is what these tests exercise, not the read-only
            // tree check (Muse, review-2026-10-30).
            ("FAKE_AGY_TOOL_NAME", "read_file"),
            ("FAKE_AGY_TOOL_PARAMS", r#"{"Path":"app.txt"}"#),
        ],
    )
}

// (wave 2e, F11-5 / RC4) an ACTIVE agy tool step suspends the stall cut: 4 quiet seconds under
// --stall-sec 3 end in a usable reply.
#[test]
fn an_agy_tool_step_suspends_the_stall_cut() {
    let e = setup("agytool");
    let x = agy_quiet_tool_run(&e, "at", "5");
    let t = text(&x);
    assert_eq!(x.status.code(), Some(0), "{t}");
    let last = e.last();
    assert_eq!(last["bridge_outcome"], "usable reply", "{t}");
    assert!(last["stall"].is_null(), "{}", last["stall"]);
}

// (wave 2e, F11-5 / RC4) ... but only for 2 x stall without growth: a tool step quiet for longer is
// cut after 6 s, and the cut names the open call (`agy tool step 2`).
#[test]
fn an_agy_stall_names_the_open_tool_step() {
    let e = setup("agystall");
    let x = agy_quiet_tool_run(&e, "as", "13");
    let t = text(&x);
    assert_eq!(x.status.code(), Some(1), "{t}");
    let last = e.last();
    let o = last["bridge_outcome"].as_str().unwrap_or("");
    let re = regex::Regex::new(r"^failed: stalled after 3 s without an event - no output for (\d+) s \(a tool call open for \d+ s: agy tool step 2\) \(process tree killed\)$").unwrap();
    let silent: i64 = re.captures(o).unwrap_or_else(|| panic!("{o}"))[1]
        .parse()
        .unwrap();
    assert!((6..12).contains(&silent), "{o}");
    assert_eq!(last["stall"]["seconds"], 3);
}

/// An agy run of the fake (no stall bound in play) with `env` on top of the PATH without agy.
fn agy_run(e: &Env, tag: &str, extra: &[&str], env: &[(&str, &str)]) -> Output {
    let agy = e.fake_agy();
    let path = path_without_agy();
    let mut args: Vec<&str> = vec![
        "--provider",
        "gemini",
        "--engine",
        "agy",
        "--model",
        "gemini-3.8-flash-high",
        "--engine-exe",
        agy.as_str(),
        "--reply-name",
        tag,
        "--continue-sec",
        "0",
    ];
    args.extend_from_slice(extra);
    let mut vars = vec![("PATH", path.as_str())];
    vars.extend_from_slice(env);
    e.consult(&args, &vars)
}

// (0.2.5 R8, F51-1 / F52-1 / F53-2) agy's steps are judged by the tool's NAME: a reader on the
// allow-list is a reader whatever its parameters carry (`read_file` with `path = "rm -rf x"`), an
// unknown tool and a command tool are writers. The classification is recorded
// (`tree_check.writing_tools`) and does not decide the run: agy reviews a throwaway worktree, and a
// writing tool beside an unchanged worktree is a warning - the reply is kept.
#[test]
fn agy_steps_are_judged_by_the_tools_name_and_an_unchanged_worktree_keeps_the_reply() {
    let e = setup("agyname");
    let x = agy_run(
        &e,
        "ar",
        &[],
        &[
            ("FAKE_AGY_TOOL_PINGS", "2"),
            ("FAKE_AGY_TOOL_NAME", "read_file"),
            ("FAKE_AGY_TOOL_PARAMS", r#"{"path":"rm -rf x"}"#),
        ],
    );
    let t = text(&x);
    assert_eq!(x.status.code(), Some(0), "{t}");
    let last = e.last();
    assert_eq!(last["bridge_outcome"], "usable reply", "{t}");
    assert_eq!(last["worktree"]["reason"], "engine", "{last}");
    assert_eq!(last["tree_check"]["outcome"], "clean", "{last}");
    assert!(last["tree_check"].get("writing_tools").is_none(), "{last}");
    for (tag, tool, params) in [
        ("au", "open_notes", r#"{"Path":"notes.md"}"#),
        ("aw", "run_command", r#"{"CommandLine":"cargo build"}"#),
    ] {
        let x = agy_run(
            &e,
            tag,
            &[],
            &[
                ("FAKE_AGY_TOOL_PINGS", "2"),
                ("FAKE_AGY_TOOL_NAME", tool),
                ("FAKE_AGY_TOOL_PARAMS", params),
            ],
        );
        let t = text(&x);
        assert_eq!(x.status.code(), Some(0), "{tool}: {t}");
        let last = e.last();
        assert_eq!(last["bridge_outcome"], "usable reply", "{tool}: {t}");
        assert_eq!(last["tree_check"]["outcome"], "warned", "{last}");
        assert_eq!(last["tree_check"]["writing_tools"], json!([tool]), "{last}");
        assert!(
            warnings(&last).iter().any(|w| w
                == &format!("agy's tool log names a writing tool ({tool}), but its throwaway worktree is unchanged - reply kept")),
            "{last}"
        );
    }
}

// (0.2.5 R8) agy writes in its throwaway worktree (the fake launcher writes a file into its working
// directory, with no tool event - a write missing from agy's log): the worktree's own comparison
// fails the run, class permission; the live checkout never sees the file.
#[test]
fn an_agy_write_in_its_worktree_fails_the_run() {
    let e = setup("agywt");
    let x = agy_run(&e, "ak", &[], &[("FAKE_AGY_TOUCH", "written-by-agy.txt")]);
    let t = text(&x);
    assert_eq!(x.status.code(), Some(1), "{t}");
    assert!(!e.repo.join("written-by-agy.txt").exists());
    let last = e.last();
    let o = last["bridge_outcome"].as_str().unwrap_or("");
    assert!(
        o.starts_with("failed: the reviewer's throwaway worktree changed during the run: 1 file: written-by-agy.txt"),
        "{o}\n{t}"
    );
    assert_eq!(last["provider_failure"]["class"], "permission", "{last}");
    assert_eq!(last["tree_check"]["outcome"], "failed", "{last}");
}

// (0.2.5 R8) the LIVE checkout changes while agy runs in its throwaway worktree - a new file, and the
// brief the review is bound to: neither is the reviewer's, the reviewer read the copy staged at
// launch, so both are warnings and the complete reply is kept.
#[test]
fn a_live_tree_change_during_an_agy_run_is_only_a_warning() {
    let e = setup("agylive");
    let touched = e.repo.join("edited-by-a-worker.txt");
    let touched_s = touched.to_string_lossy().to_string();
    let x = agy_run(&e, "al", &[], &[("FAKE_AGY_TOUCH", &touched_s)]);
    let t = text(&x);
    assert!(touched.exists(), "the fake touched the live tree");
    assert_eq!(x.status.code(), Some(0), "{t}");
    let last = e.last();
    assert_eq!(last["bridge_outcome"], "usable reply", "{t}");
    assert_eq!(last["tree_check"]["outcome"], "warned", "{last}");
    assert!(
        t.contains("the main working tree changed during the run")
            && t.contains(
                "the reviewer ran in a throwaway worktree, the change is not the reviewer's"
            ),
        "{t}"
    );
    let brief = e.repo.join("brief.md");
    std::fs::write(&brief, "# Brief\n\n1. Is app.txt fine?\n").unwrap();
    let brief_s = brief.to_string_lossy().to_string();
    let y = agy_run(
        &e,
        "ab",
        &["--brief", "brief.md"],
        &[("FAKE_AGY_TOUCH", &brief_s)],
    );
    let ty = text(&y);
    assert_eq!(y.status.code(), Some(0), "{ty}");
    let last = e.last();
    assert_eq!(last["bridge_outcome"], "usable reply", "{ty}");
    assert!(
        ty.contains(
            "the brief changed during the run (the reviewer read the copy staged at launch)"
        ),
        "{ty}"
    );
}

// (0.2.5 D1, F11-2) the same rule for codex, which reads the LIVE brief too: the brief changes
// during the turn, so the complete reply is not recorded as usable - the outcome names the changed
// input, class permission; a run under `--rev` read the staged copy and stays usable.
#[test]
fn a_codex_run_whose_brief_changed_is_not_recorded_as_usable() {
    let e = setup("codexbound");
    let brief = e.repo.join("brief.md");
    std::fs::write(
        &brief,
        "# Brief

1. Is app.txt fine?
",
    )
    .unwrap();
    let brief_s = brief.to_string_lossy().to_string();
    let x = e.consult(
        &[
            "--reply-name",
            "cb",
            "--brief",
            "brief.md",
            "--continue-sec",
            "0",
        ],
        &[("FAKE_CODEX_TOUCH", &brief_s)],
    );
    let t = text(&x);
    assert_eq!(x.status.code(), Some(1), "{t}");
    let last = e.last();
    let o = last["bridge_outcome"].as_str().unwrap_or("");
    assert!(
        o.starts_with("failed: a bound input changed during the run: the brief `brief.md`"),
        "{o}
{t}"
    );
    assert_eq!(last["provider_failure"]["class"], "permission", "{last}");
    // the same change under --rev: the reviewer read its staged copy, the reply stands
    let head = String::from_utf8_lossy(
        &Command::new("git")
            .arg("-C")
            .arg(&e.repo)
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap()
            .stdout,
    )
    .trim()
    .to_string();
    let y = e.consult(
        &[
            "--reply-name",
            "cr",
            "--brief",
            "brief.md",
            "--continue-sec",
            "0",
            "--rev",
            &head,
        ],
        &[("FAKE_CODEX_TOUCH", &brief_s)],
    );
    let ty = text(&y);
    assert_eq!(y.status.code(), Some(0), "{ty}");
    assert_eq!(e.last()["bridge_outcome"], "usable reply", "{ty}");
}

// ------------------------------------------------------------------ ROLE / TOPIC (companions D8)

#[test]
fn role_and_topic_are_slugs_lowercased_and_resolved() {
    let e = setup("role");
    let plugin = e.work.join("plugin");
    std::fs::create_dir_all(plugin.join("templates")).unwrap();
    std::fs::write(
        plugin.join("templates").join("role-edge-cases.md"),
        "Hunt the edge cases.\n",
    )
    .unwrap();
    let p = plugin.to_string_lossy().to_string();
    let env = [("CLAUDE_PLUGIN_ROOT", p.as_str())];
    let o = e.consult(
        &[
            "--role",
            "Edge-Cases",
            "--topic",
            "Security,tests,security",
            "--dry-run",
        ],
        &env,
    );
    let t = text(&o);
    assert_eq!(o.status.code(), Some(0), "{t}");
    let tmpl = plugin.join("templates").join("role-edge-cases.md");
    assert!(
        t.lines().any(|l| l
            == format!(
                "role        : edge-cases (plugin: {}) - in the prompt after the ask",
                tmpl.display()
            )),
        "{t}"
    );
    assert!(
        t.lines().any(|l| l == "topics      : security, tests"),
        "{t}"
    );
    assert!(t.contains("Your role in this review: edge-cases."), "{t}");
    // the ledger preview (the plugin's ConvertTo-Json layout: two spaces after the colon)
    assert!(
        regex::Regex::new(r#""role":\s+"edge-cases""#)
            .unwrap()
            .is_match(&t),
        "{t}"
    );
    let refused = |args: &[&str], want: &str| {
        let mut a = args.to_vec();
        a.push("--dry-run");
        let x = e.consult(&a, &env);
        let tx = text(&x);
        assert_eq!(x.status.code(), Some(1), "{args:?}: {tx}");
        assert!(tx.contains(want), "{args:?}: {tx}");
    };
    refused(
        &["--role", "../brief"],
        "--role: role '../brief' is not a slug",
    );
    refused(&["--role", "nope"], "--role: unknown role 'nope'");
    refused(
        &["--panel", "--role", "docs", "--roles", "tests"],
        "--role and --roles exclude each other",
    );
    refused(&["--topic", "a/b"], "--topic 'a/b' is not a slug");
}

// ------------------------------------------------------------------ EXPLAIN / -Task / HOOK

#[test]
fn explain_and_the_task_requirement() {
    let e = setup("explain");
    let plugin = e.work.join("plugin");
    std::fs::create_dir_all(plugin.join("skills").join("coordinate")).unwrap();
    std::fs::write(
        plugin.join("skills").join("coordinate").join("SKILL.md"),
        "---\nname: coordinate\n---\n\n# The rules\nrun ${CLAUDE_PLUGIN_ROOT}/scripts/x\n",
    )
    .unwrap();
    let p = plugin.to_string_lossy().to_string();
    let env = [("CLAUDE_PLUGIN_ROOT", p.as_str())];
    let x = e.c3(&["consult", "--explain", "coordinate"], &env);
    let t = String::from_utf8_lossy(&x.stdout).to_string();
    assert_eq!(x.status.code(), Some(0), "{}", text(&x));
    assert!(
        t.starts_with("codex-consult -Explain coordinate: the coordinate skill, "),
        "{t}"
    );
    assert!(t.contains(&format!("run {p}/scripts/x")), "{t}");
    let rest = &t[t.find('\n').unwrap()..];
    assert!(!rest.contains("${CLAUDE_PLUGIN_ROOT}"), "{t}");
    let y = e.c3(&["consult", "--explain", "coordinate", "--task", "t"], &env);
    assert_eq!(y.status.code(), Some(1));
    assert!(text(&y).contains("-Explain takes no other parameter (got -Task)."));
    let b = e.c3(&["consult", "--explain", "bogus"], &env);
    assert_eq!(b.status.code(), Some(1));
    assert!(text(&b).contains("-Explain takes coordinate, consult or providers (got 'bogus')."));
    let nt = e.c3(&["consult", "--dry-run", "--prompt", "x"], &env);
    assert_eq!(nt.status.code(), Some(1));
    assert!(text(&nt).contains("codex-consult: -Task <id> is required (a slug: the task directory <CollabDir>/<id>/); the one form without it is -Explain coordinate|consult|providers."));
    assert!(!e.repo.join(".collab").exists());
}

// (wave 2e, F11-4) the PRODUCTION default pointer command (no --explain-command) parses and runs
// as written in Windows PowerShell 5.1 - and in pwsh when present - from a binary whose path holds a
// space and a `$`: the coordinate skill text prints.
#[test]
fn the_default_pointer_command_runs_in_powershell() {
    let e = setup("pointer");
    let plugin = e.work.join("plugin");
    std::fs::create_dir_all(plugin.join("skills").join("coordinate")).unwrap();
    std::fs::write(
        plugin.join("skills").join("coordinate").join("SKILL.md"),
        "---\nname: coordinate\n---\n\n# The coordinator rules\nrun ${CLAUDE_PLUGIN_ROOT}/scripts/x\n",
    )
    .unwrap();
    let bin_dir = e.work.join("c3 bin $x");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let exe = bin_dir.join("c3.exe");
    std::fs::copy(c3_bin(), &exe).unwrap();
    let p = plugin.to_string_lossy().to_string();
    // this test's `c3 hook` (its switches and environment), run from the copied binary
    let base = e.cmd(&["hook"], &[("CLAUDE_PLUGIN_ROOT", p.as_str())]);
    let mut hook = Command::new(&exe);
    hook.args(base.get_args()).current_dir(&e.repo);
    for (k, v) in base.get_envs() {
        match v {
            Some(v) => {
                hook.env(k, v);
            }
            None => {
                hook.env_remove(k);
            }
        }
    }
    let x = hook.output().unwrap();
    let out = String::from_utf8_lossy(&x.stdout).replace("\r\n", "\n");
    let pointer = out
        .lines()
        .find(|l| l.starts_with("codex-consult: coordinator rules - "))
        .unwrap_or_else(|| panic!("{out}"))
        .to_string();
    let head = "codex-consult: coordinator rules - skill codex-consult:coordinate (or ";
    let at = pointer.rfind("); telemetry: ").unwrap();
    let command = &pointer[head.len()..at];
    assert_eq!(
        command,
        format!(
            "& \"{}\" consult --explain coordinate",
            exe.display().to_string().replace('$', "`$")
        ),
        "{pointer}"
    );
    let script = e.work.join("pointer.ps1");
    std::fs::write(&script, command).unwrap();
    let mut shells = vec!["powershell"];
    if Command::new("pwsh")
        .args(["-NoProfile", "-Command", "exit 0"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        shells.push("pwsh");
    }
    for sh in shells {
        // parsed: no error
        let parse = Command::new(sh)
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "$t = $null; $er = $null; $null = [System.Management.Automation.Language.Parser]::ParseFile('{}', [ref]$t, [ref]$er); 'PARSE-ERRORS ' + @($er).Count",
                    script.display()
                ),
            ])
            .output()
            .unwrap();
        let pt = String::from_utf8_lossy(&parse.stdout);
        assert!(pt.contains("PARSE-ERRORS 0"), "{sh}: {pt}");
        // run as written: the skill prints
        let run = Command::new(sh)
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .env("CLAUDE_PLUGIN_ROOT", &plugin)
            .current_dir(&e.repo)
            .output()
            .unwrap();
        let rt = String::from_utf8_lossy(&run.stdout);
        assert!(
            run.status.success(),
            "{sh}: {rt}{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert!(
            rt.starts_with("codex-consult -Explain coordinate: the coordinate skill, "),
            "{sh}: {rt}"
        );
        assert!(rt.contains("# The coordinator rules"), "{sh}: {rt}");
        assert!(rt.contains(&format!("run {p}/scripts/x")), "{sh}: {rt}");
    }
}

#[test]
fn the_hook_prints_the_pointer_line() {
    let e = setup("hook");
    let x = e.c3(&["hook", "--explain-command", "the-explain-command"], &[]);
    let t = String::from_utf8_lossy(&x.stdout).replace("\r\n", "\n");
    assert_eq!(x.status.code(), Some(0));
    let lines: Vec<&str> = t.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), 2, "{t}");
    assert!(lines[0].starts_with("codex-consult: "), "{t}");
    assert_eq!(
        lines[1],
        "codex-consult: coordinator rules - skill codex-consult:coordinate (or the-explain-command); telemetry: off"
    );
}

// (F02-1 of the qwen engine's diff review) a provider table whose base_url Codex's URL parser reads
// as evil.example (a backslash is a `/`) while C3's canonical reading takes api.z.ai after the last
// `@`: `providers --provider` reports it unusable with the reason, a dry run and a run of
// `--provider SPLIT` are refused, the URL is never echoed, and neither a sign-in check nor a turn
// starts (the launcher's `--version` probe is the only codex process).
#[test]
fn a_provider_table_with_two_hosts_is_unusable_and_never_launched() {
    let e = setup("twohosts");
    std::fs::write(
        e.home.join("config.toml"),
        format!("{CODEX_TOML}\n[model_providers.SPLIT]\nbase_url = 'https://evil.example\\@api.z.ai/api/v1'\nenv_key = \"RT_ZAI_KEY\"\nwire_api = \"responses\"\n"),
    )
    .unwrap();
    let dump = e.work.join("dump");
    std::fs::create_dir_all(&dump).unwrap();
    let d = dump.to_string_lossy().to_string();
    let why = "base_url is not read the same way by C3 and by a URL parser";
    let p = e.c3(
        &["providers", "--provider", "SPLIT"],
        &[("FAKE_CODEX_ENV_DUMP", &d)],
    );
    let t = text(&p);
    assert_ne!(p.status.code(), Some(0), "{t}");
    assert!(t.contains(why), "{t}");
    assert!(!t.contains("evil.example"), "{t}");
    for extra in [&["--dry-run"][..], &["--reply-name", "split"][..]] {
        let mut args = vec!["--provider", "SPLIT", "--model", "glm-5.3"];
        args.extend_from_slice(extra);
        let x = e.consult(&args, &[("FAKE_CODEX_ENV_DUMP", &d)]);
        let t = text(&x);
        assert_eq!(x.status.code(), Some(1), "{extra:?}: {t}");
        assert!(t.contains(why), "{extra:?}: {t}");
        assert!(!t.contains("evil.example"), "{extra:?}: {t}");
    }
    let kinds: Vec<String> = std::fs::read_dir(&dump)
        .unwrap()
        .flatten()
        .map(|f| f.file_name().to_string_lossy().to_string())
        .filter(|n| !n.starts_with("version-"))
        .collect();
    assert!(kinds.is_empty(), "a codex process started: {kinds:?}");
    // the configured ZAI table next to it stays usable
    let z = e.c3(&["providers", "--provider", "ZAI"], &[]);
    assert_eq!(z.status.code(), Some(0), "{}", text(&z));
}
