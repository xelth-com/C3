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
    let p = std::env::temp_dir().join(format!("c3-hook-agy-{tag}-{}-{nanos}", std::process::id()));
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

fn run_hook(
    cwd: &Path,
    home: &Path,
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
    extra_env: &[(&str, &str)],
) -> Output {
    let mut cmd = Command::new(c3_bin());
    for (k, _) in std::env::vars() {
        if k.starts_with("CODEX_CONSULT_")
            || k.starts_with("C3_")
            || k == "CLAUDE_PLUGIN_ROOT"
            || k.starts_with("ANTIGRAVITY_")
        {
            cmd.env_remove(&k);
        }
    }
    cmd.arg("hook")
        .args(args)
        .current_dir(cwd)
        .env("CODEX_HOME", home)
        .env("HOME", home)
        .env("USERPROFILE", home)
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
fn antigravity_hook_switches_cwd_and_emits_inject_steps_json() {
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

    let payload = serde_json::json!({
        "cwd": repo.to_string_lossy(),
        "hookEventName": "SessionStart"
    })
    .to_string();

    let out = run_hook(
        &plugin_dir,
        &home,
        &["--host", "antigravity"],
        Some(payload.as_bytes()),
        &[],
    );
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1, "expected one JSON line, got: {stdout}");

    let v: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    let msg = v["injectSteps"][0]["systemMessage"]["systemMessage"]
        .as_str()
        .expect("systemMessage string");
    assert!(
        msg.contains("codex-consult:"),
        "missing codex-consult line in: {msg}"
    );
    assert!(
        msg.contains("c3: WAITING RULE (Antigravity host)."),
        "missing waiting rule in: {msg}"
    );
    assert!(
        msg.contains("Do not poll in a loop and do not schedule cache-warming timers."),
        "waiting rule must not be truncated: {msg}"
    );
    assert!(
        msg.contains("without --detach"),
        "waiting rule must explain non-detach background run_command: {msg}"
    );

    // Same with C3_CHILD=1 -> {}
    let child_out = run_hook(
        &plugin_dir,
        &home,
        &["--host", "antigravity"],
        Some(payload.as_bytes()),
        &[("C3_CHILD", "1")],
    );
    assert_eq!(child_out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&child_out.stdout).trim(),
        "{}",
        "expected {{}} inside C3_CHILD"
    );

    // workspacePaths[0] fallback when cwd is absent
    let ws_payload = serde_json::json!({
        "workspacePaths": [repo.to_string_lossy()],
        "hookEventName": "SessionStart"
    })
    .to_string();
    let ws_out = run_hook(
        &plugin_dir,
        &home,
        &["--host", "antigravity"],
        Some(ws_payload.as_bytes()),
        &[],
    );
    assert_eq!(ws_out.status.code(), Some(0));
    let ws_v: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&ws_out.stdout).trim()).unwrap();
    let ws_msg = ws_v["injectSteps"][0]["systemMessage"]["systemMessage"]
        .as_str()
        .unwrap();
    assert!(ws_msg.contains("codex-consult:"), "{ws_msg}");

    // Empty stdin -> treated as {} (uses current dir), exit 0
    let empty_out = run_hook(&repo, &home, &["--host", "antigravity"], None, &[]);
    assert_eq!(empty_out.status.code(), Some(0));
    let empty_v: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&empty_out.stdout).trim()).unwrap();
    assert!(
        empty_v["injectSteps"][0]["systemMessage"]["systemMessage"]
            .as_str()
            .unwrap()
            .contains("c3: WAITING RULE (Antigravity host)."),
        "{empty_v}"
    );

    // Invalid JSON -> error message in the same JSON shape, exit 0
    let err_out = run_hook(
        &plugin_dir,
        &home,
        &["--host", "antigravity"],
        Some(b"{not-json"),
        &[],
    );
    assert_eq!(err_out.status.code(), Some(0));
    let err_v: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&err_out.stdout).trim()).unwrap();
    let err_msg = err_v["injectSteps"][0]["systemMessage"]["systemMessage"]
        .as_str()
        .unwrap();
    assert!(
        err_msg.starts_with("c3: hook check failed - "),
        "unexpected error shape: {err_msg}"
    );

    // Default `c3 hook` (omitted --host) stays plain text even with ANTIGRAVITY_AGENT set
    let default_out = run_hook(&repo, &home, &[], None, &[("ANTIGRAVITY_AGENT", "1")]);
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

    // Open stdin pipe with no EOF must degrade gracefully within the bounded stdin timeout.
    let mut open_cmd = Command::new(c3_bin());
    for (k, _) in std::env::vars() {
        if k.starts_with("CODEX_CONSULT_")
            || k.starts_with("C3_")
            || k == "CLAUDE_PLUGIN_ROOT"
            || k.starts_with("ANTIGRAVITY_")
        {
            open_cmd.env_remove(&k);
        }
    }
    open_cmd
        .args(["hook", "--host", "antigravity"])
        .current_dir(&repo)
        .env("CODEX_HOME", &home)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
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
    let open_v: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&open_out.stdout).trim()).unwrap();
    assert!(
        open_v["injectSteps"][0]["systemMessage"]["systemMessage"]
            .as_str()
            .unwrap()
            .contains("c3: WAITING RULE (Antigravity host)."),
        "{open_v}"
    );

    let _ = std::fs::remove_dir_all(&work);
}
