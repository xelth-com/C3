//! (Qwen Code host wave) `qwen-code` as a coordinator host, end to end through the real `c3`
//! binary: the SessionStart hook's plain-line output (Qwen Code injects SessionStart stdout as
//! context), its bounded stdin / cwd / source handling and C3_CHILD guard, the live marker
//! detection and the child-env scrub (the operator's `ALIBABA_API_KEY` survives), and the
//! detach waiting notice with the `/compress` wave-boundary hint (Qwen Code compacts with
//! `/compress`, not `/compact`), and the extension's `rules/` folder as Qwen Code reads it.
//!
//! The consult tests run against a fake codex `.cmd` launcher (Windows only, as
//! `compat_wave5.rs`); nothing reaches a real provider or intake. The hook tests run on both
//! platforms.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn c3_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_c3"))
}

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!("c3-qwen-{tag}-{}-{nanos}", std::process::id()));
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

/// Remove every inherited bridge, fake, C3 and host-marker variable (the Qwen markers included:
/// this suite may itself run inside a Qwen Code session).
fn scrub(cmd: &mut Command) {
    for (k, _) in std::env::vars() {
        if k.starts_with("CODEX_CONSULT_")
            || k.starts_with("FAKE_")
            || k.starts_with("C3_")
            || k.starts_with("CLAUDE")
            || k.starts_with("ANTIGRAVITY_")
            || k == "CODEX_SESSION_ID"
            || k == "AI_AGENT"
            || k == "QWEN_CODE"
            || k.starts_with("QWEN_CODE_")
            // (zcode host) and every host marker `c3_core::host` names (Z Code's included):
            // the suite reads the same from inside any coordinator session
            || c3_core::host::is_host_marker(&k)
        {
            cmd.env_remove(&k);
        }
    }
}

fn run_hook(
    cwd: &Path,
    home: &Path,
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
    extra_env: &[(&str, &str)],
) -> Output {
    let mut cmd = Command::new(c3_bin());
    scrub(&mut cmd);
    cmd.arg("hook")
        .args(args)
        .current_dir(cwd)
        .env("CODEX_HOME", home)
        .env("HOME", home)
        .env("USERPROFILE", home)
        // (idle-compact) never the developer's Claude Code settings, which `c3 hook` may write
        .env("CLAUDE_CONFIG_DIR", home.join("claude-config"))
        .env("C3_UPDATE_CHECK", "off")
        .env("C3_CI_CHECK", "off")
        .env("CODEX_CONSULT_TELEMETRY", "off")
        .env("C3_PRIORS", "off");
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    if stdin_bytes.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn c3 hook");
    if let Some(bytes) = stdin_bytes {
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(bytes).unwrap();
        drop(stdin);
    }
    child.wait_with_output().expect("wait c3 hook")
}

#[test]
fn qwen_hook_prints_plain_lines_with_the_waiting_rule_and_enters_cwd() {
    let work = scratch("hook");
    let plugin_dir = work.join("plugin-cwd");
    let repo = work.join("proj-repo");
    let home = work.join("home");
    std::fs::create_dir_all(&plugin_dir).unwrap();
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&home).unwrap();

    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "t@e.com"]);
    git(&repo, &["config", "user.name", "T"]);
    std::fs::write(repo.join("README.md"), "hi\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);

    let payload = serde_json::json!({
        "session_id": "s-1",
        "cwd": repo.to_string_lossy(),
        "hook_event_name": "SessionStart",
        "source": "startup"
    })
    .to_string();

    let out = run_hook(
        &plugin_dir,
        &home,
        &["--host", "qwen-code"],
        Some(payload.as_bytes()),
        &[],
    );
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    // Plain lines (Qwen Code injects SessionStart stdout as context), never the Antigravity JSON.
    assert!(
        !stdout.trim_start().starts_with('{'),
        "qwen hook must stay plain text: {stdout}"
    );
    assert!(stdout.contains("codex-consult:"), "{stdout}");
    assert!(
        stdout.contains("c3: WAITING RULE (Qwen Code host)."),
        "missing waiting rule in: {stdout}"
    );
    assert!(
        stdout.contains("Do not poll in a tight loop."),
        "waiting rule must not be truncated: {stdout}"
    );
    assert!(stdout.contains("task-notification"), "{stdout}");
    assert!(stdout.contains("loop_wakeup"), "{stdout}");
    // (F02-3) the pointer names the skill as the Qwen extension registers it.
    assert!(
        stdout.contains("skill c3:coordinate (or"),
        "qwen mode must name c3:coordinate: {stdout}"
    );

    // Same with C3_CHILD=1 -> no coordinator lines at all, exit 0.
    let child_out = run_hook(
        &plugin_dir,
        &home,
        &["--host", "qwen-code"],
        Some(payload.as_bytes()),
        &[("C3_CHILD", "1")],
    );
    assert_eq!(child_out.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&child_out.stdout).trim().is_empty(),
        "expected no output inside C3_CHILD"
    );

    // Empty stdin -> treated as {} (uses the current dir), exit 0.
    let empty_out = run_hook(&repo, &home, &["--host", "qwen-code"], None, &[]);
    assert_eq!(empty_out.status.code(), Some(0));
    let empty_stdout = String::from_utf8_lossy(&empty_out.stdout);
    assert!(
        empty_stdout.contains("c3: WAITING RULE (Qwen Code host)."),
        "{empty_stdout}"
    );

    // Invalid JSON -> one error line plus the waiting rule, exit 0.
    let err_out = run_hook(
        &plugin_dir,
        &home,
        &["--host", "qwen-code"],
        Some(b"{not-json"),
        &[],
    );
    assert_eq!(err_out.status.code(), Some(0));
    let err_stdout = String::from_utf8_lossy(&err_out.stdout);
    assert!(
        err_stdout.contains("c3: hook check failed - "),
        "unexpected error shape: {err_stdout}"
    );
    assert!(
        err_stdout.contains(&format!(
            "{}\nc3: WAITING RULE (Qwen Code host).",
            c3::hook::GO_AHEAD_RULE
        )),
        "the waiting rule is printed on the error path too: {err_stdout}"
    );

    // Default `c3 hook` (omitted --host) stays the plain Claude Code output even with the Qwen
    // markers set: no Qwen waiting rule there.
    let default_out = run_hook(
        &repo,
        &home,
        &[],
        None,
        &[("QWEN_CODE_SESSION_ID", "s-1"), ("QWEN_CODE", "1")],
    );
    assert_eq!(default_out.status.code(), Some(0));
    let default_stdout = String::from_utf8_lossy(&default_out.stdout);
    assert!(
        default_stdout.contains("codex-consult:"),
        "{default_stdout}"
    );
    assert!(
        !default_stdout.contains("WAITING RULE (Qwen Code host)."),
        "auto mode must not append the Qwen rule: {default_stdout}"
    );
    // Auto mode keeps the Claude Code plugin's skill name byte-identical.
    assert!(
        default_stdout.contains("skill codex-consult:coordinate (or"),
        "auto mode must keep codex-consult:coordinate: {default_stdout}"
    );

    // Open stdin pipe with no EOF must degrade gracefully within the bounded stdin timeout.
    let mut open_cmd = Command::new(c3_bin());
    scrub(&mut open_cmd);
    open_cmd
        .args(["hook", "--host", "qwen-code"])
        .current_dir(&repo)
        .env("CODEX_HOME", &home)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("CLAUDE_CONFIG_DIR", home.join("claude-config"))
        .env("C3_UPDATE_CHECK", "off")
        .env("C3_CI_CHECK", "off")
        .env("CODEX_CONSULT_TELEMETRY", "off")
        .env("C3_PRIORS", "off")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let start = std::time::Instant::now();
    let mut open_child = open_cmd.spawn().expect("spawn open-pipe c3 hook");
    let held_stdin = open_child.stdin.take();
    let open_out = open_child.wait_with_output().expect("wait open-pipe hook");
    drop(held_stdin);
    assert_eq!(open_out.status.code(), Some(0));
    assert!(
        start.elapsed() < std::time::Duration::from_secs(5),
        "open-pipe hook hung for {:?}",
        start.elapsed()
    );
    assert!(
        String::from_utf8_lossy(&open_out.stdout).contains("c3: WAITING RULE (Qwen Code host)."),
        "{}",
        String::from_utf8_lossy(&open_out.stdout)
    );

    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn qwen_hook_compact_source_rehydrates_the_coordinator() {
    let work = scratch("compact");
    let repo = work.join("repo");
    let home = work.join("home");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "t@e.com"]);
    git(&repo, &["config", "user.name", "T"]);
    std::fs::write(repo.join("README.md"), "hi\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);

    let identity = [("CODEX_CONSULT_COORDINATOR", "openai :: gpt-5.1")];
    let compact = serde_json::json!({
        "cwd": repo.to_string_lossy(),
        "hook_event_name": "SessionStart",
        "source": "compact"
    })
    .to_string();
    let out = run_hook(
        &repo,
        &home,
        &["--host", "qwen-code"],
        Some(compact.as_bytes()),
        &identity,
    );
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("after compaction - coordinator openai :: gpt-5.1 recorded"),
        "the compact source must re-hydrate the coordinator: {stdout}"
    );

    // The startup source prints no re-hydration line.
    let startup = serde_json::json!({
        "cwd": repo.to_string_lossy(),
        "hook_event_name": "SessionStart",
        "source": "startup"
    })
    .to_string();
    let out = run_hook(
        &repo,
        &home,
        &["--host", "qwen-code"],
        Some(startup.as_bytes()),
        &identity,
    );
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("after compaction"),
        "startup must not re-hydrate: {stdout}"
    );

    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn qwen_hook_falls_back_to_the_cli_source_when_the_input_has_none() {
    let work = scratch("clisource");
    let repo = work.join("repo");
    let home = work.join("home");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "t@e.com"]);
    git(&repo, &["config", "user.name", "T"]);
    std::fs::write(repo.join("README.md"), "hi\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);

    let identity = [("CODEX_CONSULT_COORDINATOR", "openai :: gpt-5.1")];

    // (F02-4) --source compact with NO stdin JSON: the CLI source is the fallback, so the R30
    // re-hydration line is printed.
    let out = run_hook(
        &repo,
        &home,
        &["--host", "qwen-code", "--source", "compact"],
        None,
        &identity,
    );
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("after compaction - coordinator openai :: gpt-5.1 recorded"),
        "the CLI --source must be the fallback: {stdout}"
    );

    // Empty stdin ({} after the bounded read) is the same case.
    let out = run_hook(
        &repo,
        &home,
        &["--host", "qwen-code", "--source", "compact"],
        Some(b""),
        &identity,
    );
    assert_eq!(out.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("after compaction"),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );

    // The input's own source WINS over the CLI flag: source startup + --source compact prints
    // no re-hydration line.
    let startup = serde_json::json!({
        "cwd": repo.to_string_lossy(),
        "hook_event_name": "SessionStart",
        "source": "startup"
    })
    .to_string();
    let out = run_hook(
        &repo,
        &home,
        &["--host", "qwen-code", "--source", "compact"],
        Some(startup.as_bytes()),
        &identity,
    );
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("after compaction"),
        "the input's source must win over the CLI flag: {stdout}"
    );

    let _ = std::fs::remove_dir_all(&work);
}

// ------------------------------------------------------------------ extension rules

fn plugin_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("plugin")
}

/// Qwen Code's `collectMdFiles`: every regular `*.md` file under `dir`, recursively (a symlink
/// entry is neither a file nor a directory to it).
fn qwen_rule_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()) {
        let kind = entry.file_type().unwrap();
        let name = entry.file_name().to_string_lossy().to_string();
        if kind.is_dir() {
            qwen_rule_files(&entry.path(), out);
        } else if kind.is_file() && name.ends_with(".md") {
            out.push(entry.path());
        }
    }
}

/// The `paths` of a rule as Qwen Code's `parseRuleFile` reads them: BOM and CR dropped, then a
/// leading `---` block; `paths` is a YAML list or one string. `None` when there are none.
fn qwen_rule_paths(raw: &str) -> Option<Vec<String>> {
    let text = raw.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let rest = text.strip_prefix("---\n")?;
    let end = rest.find("\n---")?;
    let lines: Vec<&str> = rest[..end].lines().collect();
    let unquote = |s: &str| s.trim().trim_matches('"').trim_matches('\'').to_string();
    let at = lines.iter().position(|l| l.starts_with("paths:"))?;
    let inline = lines[at]["paths:".len()..].trim();
    let paths: Vec<String> = if let Some(list) = inline.strip_prefix('[') {
        list.trim_end_matches(']').split(',').map(unquote).collect()
    } else if !inline.is_empty() {
        vec![unquote(inline)]
    } else {
        lines[at + 1..]
            .iter()
            .map_while(|l| l.trim_start().strip_prefix("- "))
            .map(unquote)
            .collect()
    };
    let paths: Vec<String> = paths.into_iter().filter(|p| !p.is_empty()).collect();
    (!paths.is_empty()).then_some(paths)
}

#[test]
fn qwen_skips_every_extension_rule_without_a_warning() {
    // Qwen Code links the whole `plugin/` folder as the extension and reads `<extension>/rules`
    // itself (no manifest key renames or turns that off). A rule there without `paths:` is
    // skipped with a warning on every start; a rule with `paths:` is conditional and injected
    // only when a touched file's project-relative path matches one of them. Those relative paths
    // never start with `/`, so a pattern that does can never match: the rule (Antigravity's
    // `rules/AGENTS.md`) is neither warned about nor loaded.
    let plugin = plugin_dir();
    let mut files = Vec::new();
    qwen_rule_files(&plugin.join("rules"), &mut files);
    assert!(!files.is_empty(), "plugin/rules/ holds Antigravity's rule");
    for file in &files {
        let raw = std::fs::read_to_string(file).unwrap();
        let paths = qwen_rule_paths(&raw)
            .unwrap_or_else(|| panic!("{}: no `paths:`, Qwen Code warns", file.display()));
        for p in &paths {
            assert!(
                p.starts_with('/') && !p.contains(['*', '?', '{', '[']),
                "{}: `{p}` could match a project file, Qwen Code would load the rule",
                file.display()
            );
        }
    }

    // the extension's own context file stays Qwen Code's: Antigravity's text is not copied in
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(plugin.join("qwen-extension.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["contextFileName"], "QWEN.md");
    let qwen_md = std::fs::read_to_string(plugin.join("QWEN.md")).unwrap();
    assert!(!qwen_md.contains("C3 in Antigravity"), "{qwen_md}");
}

#[test]
fn the_qwen_rule_reader_matches_qwen_code() {
    assert_eq!(qwen_rule_paths("# no frontmatter\n"), None);
    assert_eq!(qwen_rule_paths("---\ntrigger: always_on\n---\nx\n"), None);
    assert_eq!(qwen_rule_paths("---\npaths: []\n---\nx\n"), None);
    assert_eq!(
        qwen_rule_paths("\u{feff}---\r\npaths:\r\n  - \"/a\"\r\n  - '/b'\r\n---\r\nx\r\n"),
        Some(vec!["/a".to_string(), "/b".to_string()])
    );
    assert_eq!(
        qwen_rule_paths("---\npaths: [\"/a\", src/**]\n---\n"),
        Some(vec!["/a".to_string(), "src/**".to_string()])
    );
    assert_eq!(
        qwen_rule_paths("---\npaths: src/**\n---\n"),
        Some(vec!["src/**".to_string()])
    );
}

// ------------------------------------------------------------------ consult (fake codex, Windows)

#[cfg(windows)]
mod consult {
    use super::*;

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

    pub struct Env {
        pub work: PathBuf,
        pub repo: PathBuf,
        pub home: PathBuf,
        pub fake: PathBuf,
        pub reply: PathBuf,
    }

    pub fn setup(tag: &str) -> Env {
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
        /// `c3 consult --task t --prompt x <extra>` in the repo with only this test's switches.
        pub fn consult(&self, extra: &[&str], env: &[(&str, &str)]) -> Output {
            let mut cmd = Command::new(c3_bin());
            scrub(&mut cmd);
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
    }

    pub fn text(o: &Output) -> String {
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        )
        .replace("\r\n", "\n")
    }

    #[test]
    fn qwen_markers_record_host_and_scrub_names_keeping_the_alibaba_key() {
        let e = setup("qwenhost");
        let o = e.consult(
            &["--reply-name", "qw"],
            &[
                ("QWEN_CODE", "1"),
                ("QWEN_CODE_SESSION_ID", "s-1"),
                ("QWEN_CODE_PROJECT_DIR", "C:\\proj"),
                ("QWEN_CODE_LAUNCHER_PID", "4242"),
                ("ALIBABA_API_KEY", "operator-key"),
            ],
        );
        let t = text(&o);
        assert_eq!(o.status.code(), Some(0), "{t}");
        let p = e.repo.join(".collab").join("t").join("sessions.json");
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let entry = v["codex"]["consults"].as_array().unwrap().last().unwrap();
        assert_eq!(entry["coordinator"]["host"], "qwen-code");
        assert_eq!(entry["coordinator"]["host_by"], "markers");
        assert_eq!(entry["coordinator"]["source"], "inferred");
        let scrubbed: Vec<String> = entry["child_env_scrubbed"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect();
        for name in [
            "QWEN_CODE",
            "QWEN_CODE_SESSION_ID",
            "QWEN_CODE_PROJECT_DIR",
            "QWEN_CODE_LAUNCHER_PID",
        ] {
            assert!(scrubbed.contains(&name.to_string()), "{scrubbed:?}");
        }
        assert!(
            !scrubbed.contains(&"ALIBABA_API_KEY".to_string()),
            "ALIBABA_API_KEY must not be scrubbed: {scrubbed:?}"
        );
        // The key itself never reaches the ledger text.
        let raw = std::fs::read_to_string(p).unwrap();
        assert!(!raw.contains("operator-key"), "a key value leaked");
    }

    #[test]
    fn c3_host_qwen_code_override_is_accepted() {
        let e = setup("qwenoverride");
        let o = e.consult(&["--dry-run"], &[("C3_HOST", "qwen-code")]);
        let t = text(&o);
        assert_eq!(o.status.code(), Some(0), "{t}");
        assert!(
            t.contains("host qwen-code (inferred, a hint)"),
            "expected the qwen-code host in the dry run: {t}"
        );
    }

    #[test]
    fn qwen_detach_uses_the_qwen_notice_and_the_compress_hint() {
        let e = setup("qwendetach");
        let o = e.consult(
            &["--detach", "--reply-name", "d1"],
            &[("C3_HOST", "qwen-code")],
        );
        let stderr = String::from_utf8_lossy(&o.stderr);
        assert_eq!(o.status.code(), Some(0), "{}", text(&o));
        assert!(
            stderr.contains("waiting rule (Qwen Code):"),
            "expected the qwen waiting notice on stderr: {stderr}"
        );
        assert!(
            stderr.contains("compact now (wave boundary): /compress keep the task"),
            "qwen-code must get the /compress wave-boundary hint: {stderr}"
        );
        assert!(
            !stderr.contains("/compact keep"),
            "qwen-code must not get the /compact hint: {stderr}"
        );
    }

    #[test]
    fn a_clean_env_detach_keeps_the_compact_hint_and_the_default_notice() {
        let e = setup("cleandetach");
        let o = e.consult(&["--detach", "--reply-name", "d2"], &[]);
        let stderr = String::from_utf8_lossy(&o.stderr);
        assert_eq!(o.status.code(), Some(0), "{}", text(&o));
        assert!(
            stderr.contains("compact now (wave boundary): /compact keep the task"),
            "the default host keeps /compact: {stderr}"
        );
        assert!(
            stderr.contains("ScheduleWakeup with delaySeconds 1800"),
            "the default host keeps the ScheduleWakeup notice: {stderr}"
        );
    }
}
