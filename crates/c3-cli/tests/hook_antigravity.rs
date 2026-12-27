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

fn hook_command(cwd: &Path, home: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(c3_bin());
    for (k, _) in std::env::vars() {
        if k.starts_with("CODEX_CONSULT_")
            || k.starts_with("C3_")
            || k == "CLAUDE_PLUGIN_ROOT"
            || k.starts_with("ANTIGRAVITY_")
            || k == "QWEN_CODE"
            || k.starts_with("QWEN_CODE_")
            // (zcode host) and every host marker `c3_core::host` names (Z Code's included):
            // the suite reads the same from inside any coordinator session
            || c3_core::host::is_host_marker(&k)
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
        // (idle-compact) never the developer's Claude Code settings, which `c3 hook` may write
        .env("CLAUDE_CONFIG_DIR", home.join("claude-config"))
        .env("C3_UPDATE_CHECK", "off")
        .env("C3_CI_CHECK", "off")
        .env("C3_MAINTAIN", "off")
        .env("CODEX_CONSULT_TELEMETRY", "off")
        .env("C3_PRIORS", "off");
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd
}

fn run_hook(
    cwd: &Path,
    home: &Path,
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
    extra_env: &[(&str, &str)],
) -> Output {
    let mut cmd = hook_command(cwd, home, args);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    if stdin_bytes.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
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

    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn codex_session_start_injects_context_and_honors_the_event_source() {
    let work = scratch("codex");
    let args = ["--host", "codex"];
    let coordinator = [("CODEX_CONSULT_COORDINATOR", "test :: fixture")];
    for source in ["startup", "compact"] {
        let payload = serde_json::json!({
            "hook_event_name": "SessionStart",
            "source": source,
            "cwd": work,
        });
        let out = run_hook(
            &work,
            &work,
            &args,
            Some(payload.to_string().as_bytes()),
            &coordinator,
        );
        assert!(out.status.success());
        let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let context = &value["hookSpecificOutput"];
        assert_eq!(context["hookEventName"], "SessionStart");
        let message = context["additionalContext"].as_str().unwrap();
        assert!(message.contains("skill c3:coordinate"), "{message}");
        for instruction in ["--detach", "--wait-timeout-sec", "--status --id"] {
            assert!(message.contains(instruction), "{message}");
        }
        assert_eq!(
            message.contains("after compaction"),
            source == "compact",
            "{message}"
        );
    }

    let absent = serde_json::json!({"cwd": work.join("absent")}).to_string();
    for (input, expected) in [
        (absent.as_str(), "cannot enter workspace"),
        ("{", "invalid hook JSON"),
    ] {
        let out = run_hook(&work, &work, &args, Some(input.as_bytes()), &[]);
        assert!(out.status.success());
        let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(
            value["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .unwrap()
                .contains(expected),
            "{value}"
        );
    }

    let child = run_hook(&work, &work, &args, Some(b"{"), &[("C3_CHILD", "1")]);
    assert!(child.status.success());
    assert_eq!(String::from_utf8_lossy(&child.stdout).trim(), "{}");
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn structured_hooks_finish_with_stdin_still_open() {
    let work = scratch("open-stdin");
    for host in ["antigravity", "codex"] {
        let mut child = hook_command(&work, &work, &["--host", host])
            .stdin(Stdio::piped())
            .spawn()
            .expect("spawn open-pipe c3 hook");
        let held_stdin = child.stdin.take().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        while child.try_wait().unwrap().is_none() {
            if std::time::Instant::now() >= deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("{host} hook did not finish with stdin open");
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let output = child.wait_with_output().unwrap();
        drop(held_stdin);
        assert!(output.status.success());
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let context = match host {
            "antigravity" => &value["injectSteps"][0]["systemMessage"]["systemMessage"],
            _ => &value["hookSpecificOutput"]["additionalContext"],
        };
        assert!(
            context.as_str().unwrap().contains("codex-consult:"),
            "{value}"
        );
    }
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn antigravity_plugin_rule_stays_an_always_on_agents_md() {
    // Antigravity reads the plugin rule from `rules/AGENTS.md` itself: a flat folder, that exact
    // name (`agy plugin validate` counts no rule for `AGENTS.MD`, `AGENTS.markdown` or
    // `rules/<dir>/AGENTS.md`), always on while the plugin is enabled, 24,000 bytes at most.
    // The `---` block in front is there for Qwen Code (see `host_qwen.rs`); Antigravity keeps
    // the rule always on with it (`trigger: always_on`, and no `globs` to make it conditional).
    let plugin = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("plugin");
    let mut names: Vec<String> = std::fs::read_dir(plugin.join("rules"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    assert_eq!(names, vec!["AGENTS.md".to_string()]);

    let raw = std::fs::read(plugin.join("rules").join("AGENTS.md")).unwrap();
    assert!(raw.len() <= 24_000, "{} bytes", raw.len());
    let text = String::from_utf8(raw).unwrap().replace("\r\n", "\n");
    let rest = text.strip_prefix("---\n").expect("a leading --- block");
    let end = rest.find("\n---\n").expect("the block closes");
    let block: Vec<&str> = rest[..end].lines().collect();
    assert!(block.contains(&"trigger: always_on"), "{block:?}");
    assert!(!block.iter().any(|l| l.starts_with("globs:")), "{block:?}");
    let body = &rest[end + "\n---\n".len()..];
    assert!(body.starts_with("# C3 in Antigravity\n"), "{body}");
    assert!(body.contains("NotificationTimeoutSeconds"), "{body}");
}
