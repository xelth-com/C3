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
    let p = std::env::temp_dir().join(format!("c3-hook-kimi-{tag}-{}-{nanos}", std::process::id()));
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

fn clean_host_env(cmd: &mut Command) {
    for (k, _) in std::env::vars() {
        if k.starts_with("CODEX_CONSULT_")
            || k.starts_with("C3_")
            || k == "CLAUDE_PLUGIN_ROOT"
            || k.starts_with("ANTIGRAVITY_")
            || k == "KIMI_CODE_SESSION_ID"
            || k == "KIMI_CODE_WORKSPACE_ID"
            // (zcode host) and every host marker `c3_core::host` names (Z Code's included):
            // the suite reads the same from inside any coordinator session
            || c3_core::host::is_host_marker(&k)
        {
            cmd.env_remove(&k);
        }
    }
}

fn isolated_hook(cwd: &Path, home: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(c3_bin());
    clean_host_env(&mut cmd);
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
    cmd
}

fn run_hook(
    cwd: &Path,
    home: &Path,
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
    extra_env: &[(&str, &str)],
) -> Output {
    let mut cmd = isolated_hook(cwd, home, args);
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

fn context(output: &Output) -> String {
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    value["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .expect("Kimi additionalContext string")
        .to_string()
}

#[test]
fn kimi_hook_switches_cwd_and_emits_session_start_context() {
    let work = scratch("cwd");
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
    git(&repo, &["branch", "-M", "main"]);
    git(&repo, &["checkout", "-q", "-b", "feature"]);
    std::fs::write(repo.join("feature.txt"), "feature\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "feature"]);

    let payload = serde_json::json!({
        "cwd": repo.to_string_lossy(),
        "session_id": "session-marker",
        "client_type": "cli",
        "hook_event_name": "SessionStart",
        "source": "startup"
    })
    .to_string();

    let out = run_hook(
        &plugin_dir,
        &home,
        &["--host", "kimi-code"],
        Some(payload.as_bytes()),
        &[
            ("CODEX_CONSULT_TEST_MODE", "1"),
            ("CODEX_CONSULT_TEST_BRANCH_DEADLINE_MS", "60000"),
        ],
    );
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1, "expected one JSON line, got: {stdout}");

    let v: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "SessionStart");
    let msg = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .expect("additionalContext string");
    assert!(
        msg.contains("codex-consult:"),
        "missing codex-consult line in: {msg}"
    );
    assert!(
        msg.contains("skill c3:coordinate") && !msg.contains("skill codex-consult:coordinate"),
        "Kimi must point to its qualified skill name: {msg}"
    );
    assert!(
        msg.contains("1 branch(es) without a recorded state - c3 branches"),
        "the payload cwd must select the scratch repository: {msg}"
    );
    assert!(
        msg.contains("c3: WAITING RULE (Kimi Code host)."),
        "missing waiting rule in: {msg}"
    );
    assert!(
        msg.contains("Do not poll in a loop and do not schedule cache-warming timers."),
        "waiting rule must not be truncated: {msg}"
    );
    assert!(
        msg.contains("c3 consult --detach")
            && msg.contains("automatic completion notification")
            && msg.contains("--status")
            && msg.contains("bounded --wait"),
        "waiting rule must explain Kimi's background means: {msg}"
    );
    assert!(
        msg.contains("Kimi has no compact-source SessionStart"),
        "waiting rule must explain compaction recovery: {msg}"
    );

    let child_out = run_hook(
        &plugin_dir,
        &home,
        &["--host", "kimi-code"],
        Some(b"{not-json"),
        &[("C3_CHILD", "1")],
    );
    assert_eq!(child_out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&child_out.stdout).trim(),
        "{}",
        "expected {{}} inside C3_CHILD"
    );

    let empty_out = run_hook(&repo, &home, &["--host", "kimi-code"], None, &[]);
    assert_eq!(empty_out.status.code(), Some(0));
    assert!(
        context(&empty_out).contains("c3: WAITING RULE (Kimi Code host)."),
        "{}",
        String::from_utf8_lossy(&empty_out.stdout)
    );

    let err_out = run_hook(
        &plugin_dir,
        &home,
        &["--host", "kimi-code"],
        Some(b"{not-json"),
        &[],
    );
    assert_eq!(err_out.status.code(), Some(0));
    let err_v: serde_json::Value = serde_json::from_slice(&err_out.stdout).unwrap();
    assert_eq!(err_v["hookSpecificOutput"]["hookEventName"], "SessionStart");
    let err_msg = err_v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        err_msg.starts_with("c3: hook check failed - invalid hook JSON:"),
        "unexpected error shape: {err_msg}"
    );

    let default_out = run_hook(
        &repo,
        &home,
        &[],
        None,
        &[
            ("KIMI_CODE_SESSION_ID", "session-marker"),
            ("KIMI_CODE_WORKSPACE_ID", "workspace-marker"),
        ],
    );
    assert_eq!(default_out.status.code(), Some(0));
    let default_stdout = String::from_utf8_lossy(&default_out.stdout);
    assert!(
        !default_stdout.trim_start().starts_with('{'),
        "default hook must stay plain text: {default_stdout}"
    );
    assert!(
        default_stdout.contains("codex-consult:"),
        "{default_stdout}"
    );

    let mut open_cmd = isolated_hook(&repo, &home, &["--host", "kimi-code"]);
    open_cmd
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
        context(&open_out).contains("c3: WAITING RULE (Kimi Code host)."),
        "{}",
        String::from_utf8_lossy(&open_out.stdout)
    );

    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn kimi_plugin_manifest_declares_existing_shared_capabilities() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("plugin");
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join(".kimi-plugin/plugin.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["name"], "c3");
    assert!(manifest["description"]
        .as_str()
        .is_some_and(|s| !s.is_empty()));
    assert!(manifest.get("version").is_none());
    for field in ["skills", "systemPromptPath"] {
        let relative = manifest[field].as_str().unwrap();
        assert!(relative.starts_with("./"), "{field}: {relative}");
        assert!(root.join(relative).exists(), "missing {field}: {relative}");
    }
    assert!(manifest.get("sessionStart").is_none());
    assert_eq!(manifest["mcpServers"]["c3"]["command"], "c3");
    assert_eq!(
        manifest["mcpServers"]["c3"]["args"],
        serde_json::json!(["mcp"])
    );
    let hooks = manifest["hooks"].as_array().unwrap();
    assert_eq!(hooks.len(), 1);
    assert_eq!(hooks[0]["event"], "SessionStart");
    assert_eq!(hooks[0]["command"], "c3 hook --host kimi-code");
    assert_eq!(hooks[0]["timeout"], 20);
}
