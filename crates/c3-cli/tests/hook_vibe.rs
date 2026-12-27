//! (vibe host) Mistral Vibe CLI as a coordinator host, end to end through the real `c3` binary:
//!
//! - `c3 hook --host vibe`: the SessionStart lines as ONE
//!   `{"hook_specific_output":{"additional_context":...}}` line - the only context field a Vibe
//!   `session_start` hook's reply is read for - the workspace from the event's `cwd`, sources
//!   `startup`/`resume`/`clear`/`fork` (none adds the R30 line; `--source` is the fallback), `{}`
//!   inside a C3 child, a failure in the same shape plus the waiting rule, always exit 0;
//! - `--detach`: the Vibe waiting notice and no R30 `/compact` hint (covered in compat_wave5);
//! - `c3 mcp` read-only inside a C3 child that still carries Vibe session markers;
//! - the plugin wires Vibe over the shared skills without duplicating them, and the other hosts'
//!   files are untouched.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

fn c3_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_c3"))
}

fn plugin_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("plugin")
}

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!("c3-vibe-{tag}-{}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn is_host_marker_name(k: &str) -> bool {
    k.starts_with("CLAUDE") || k.starts_with("ZAI_") || c3_core::host::is_host_marker(k)
}

fn c3_cmd(home: &Path) -> Command {
    let mut cmd = Command::new(c3_bin());
    for (k, _) in std::env::vars() {
        if k.starts_with("CODEX_CONSULT_")
            || k.starts_with("FAKE_")
            || k.starts_with("C3_")
            || is_host_marker_name(&k)
        {
            cmd.env_remove(&k);
        }
    }
    cmd.env("CODEX_HOME", home)
        .env("HOME", home)
        .env("USERPROFILE", home)
        // (idle-compact) never the developer's Claude Code settings, which `c3 hook` may write
        .env("CLAUDE_CONFIG_DIR", home.join("claude-config"))
        .env("C3_UPDATE_CHECK", "off")
        .env("C3_CI_CHECK", "off")
        .env("C3_BRANCH_CHECK", "off")
        .env("CODEX_CONSULT_TELEMETRY", "off")
        .env("C3_PRIORS", "off")
        .env("C3_TELEMETRY_HUB", "http://127.0.0.1:9/T");
    cmd
}

fn run_hook(
    cwd: &Path,
    home: &Path,
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
    extra_env: &[(&str, &str)],
) -> Output {
    let mut cmd = c3_cmd(home);
    cmd.arg("hook").args(args).current_dir(cwd);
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

fn git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("git on PATH");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
}

fn init_repo(repo: &Path) {
    std::fs::create_dir_all(repo).unwrap();
    git(repo, &["init", "-q"]);
    git(repo, &["config", "user.email", "t@e.com"]);
    git(repo, &["config", "user.name", "T"]);
    std::fs::write(repo.join("README.md"), "hi\n").unwrap();
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-q", "-m", "init"]);
}

/// The `session_start` event a Vibe session sends a hook: `hook_event_name`, `session_id`,
/// `cwd`, `source` (`startup`/`resume`/`clear`/`fork`), `agent_name`, `model`.
fn vibe_event(workspace: &Path, source: &str, cwd: Option<&Path>) -> String {
    let mut v = json!({
        "hook_event_name": "session_start",
        "session_id": "s-1",
        "parent_session_id": null,
        "transcript_path": workspace.join("session.jsonl").to_string_lossy(),
        "source": source,
        "agent_name": "default",
        "model": "mistral-medium-3.5",
    });
    if let Some(dir) = cwd {
        v["cwd"] = json!(dir.to_string_lossy());
    } else {
        v["cwd"] = json!(workspace.to_string_lossy());
    }
    v.to_string()
}

const VIBE_RULE_PREFIX: &str = "c3: WAITING RULE (Vibe host).";

/// The one JSON line's `hook_specific_output.additional_context` string.
fn vibe_message(out: &Output) -> String {
    assert_eq!(out.status.code(), Some(0), "the hook always exits 0");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1, "expected one JSON line, got: {stdout}");
    let v: Value = serde_json::from_str(lines[0]).unwrap_or_else(|e| panic!("bad JSON: {e}"));
    assert_eq!(v.as_object().map(|o| o.len()), Some(1), "{v}");
    v["hook_specific_output"]["additional_context"]
        .as_str()
        .expect("additional_context string")
        .to_string()
}

#[test]
fn vibe_hook_prints_one_additional_context_line() {
    let work = scratch("hook");
    let elsewhere = work.join("elsewhere");
    let repo = work.join("repo");
    let home = work.join("home");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    init_repo(&repo);

    let msg = vibe_message(&run_hook(
        &elsewhere,
        &home,
        &["--host", "vibe"],
        Some(vibe_event(&repo, "startup", None).as_bytes()),
        &[],
    ));
    assert!(msg.contains("codex-consult: "), "{msg}");
    assert!(msg.contains("skill c3:coordinate"), "{msg}");
    assert!(msg.contains(VIBE_RULE_PREFIX), "{msg}");
    assert!(!msg.contains("after compaction"), "{msg}");
    assert!(!msg.contains("ScheduleWakeup"), "{msg}");
    assert!(!msg.contains("skill codex-consult:coordinate"), "{msg}");
    let exe = c3_bin();
    // CARGO_BIN_EXE_c3 may carry forward slashes when the suite runs under Git Bash; the hook
    // prints its own current_exe with backslashes on Windows.
    let exe_norm = exe.to_string_lossy().replace('/', "\\");
    if cfg!(windows) {
        assert!(
            msg.contains(&format!("& \"{}\" consult --explain coordinate", exe_norm)),
            "{msg}"
        );
    } else {
        assert!(
            msg.contains(&format!("'{}' consult --explain coordinate", exe.display())),
            "{msg}"
        );
    }

    // every Vibe source (startup/resume/clear/fork) computes the lines; none adds the R30 line,
    // whatever `--source` says - only the fallback (an event naming no Vibe source) honours it.
    let identity = [("CODEX_CONSULT_COORDINATOR", "openai :: gpt-5.1")];
    for source in ["startup", "resume", "clear", "fork"] {
        let m = vibe_message(&run_hook(
            &elsewhere,
            &home,
            &["--host", "vibe", "--source", "compact"],
            Some(vibe_event(&repo, source, None).as_bytes()),
            &identity,
        ));
        assert!(
            !m.contains("after compaction"),
            "source {source} must not rehydrate: {m}"
        );
    }
    // `--source compact` applies only when the event names no Vibe source.
    let fallback = vibe_message(&run_hook(
        &elsewhere,
        &home,
        &["--host", "vibe", "--source", "compact"],
        Some(vibe_event(&repo, "compact", None).as_bytes()),
        &identity,
    ));
    assert!(
        fallback.contains("after compaction - coordinator openai :: gpt-5.1 recorded"),
        "{fallback}"
    );

    // an explicit `cwd` wins over the session's; a missing workspace fails closed in the JSON
    // shape, with the waiting rule still present.
    let with_cwd = vibe_message(&run_hook(
        &elsewhere,
        &home,
        &["--host", "vibe"],
        Some(vibe_event(&elsewhere, "resume", Some(&repo)).as_bytes()),
        &[],
    ));
    assert!(with_cwd.contains("codex-consult: "), "{with_cwd}");
    assert!(with_cwd.contains(VIBE_RULE_PREFIX), "{with_cwd}");

    let missing = work.join("no-such-workspace");
    let failed = vibe_message(&run_hook(
        &elsewhere,
        &home,
        &["--host", "vibe"],
        Some(vibe_event(&missing, "startup", Some(&missing)).as_bytes()),
        &[],
    ));
    assert!(
        failed.contains("c3: hook check failed - cannot enter workspace '"),
        "{failed}"
    );
    assert!(
        failed.contains(&format!("{}\n{VIBE_RULE_PREFIX}", c3::hook::GO_AHEAD_RULE)),
        "{failed}"
    );

    // invalid JSON on stdin: the failure path, same shape, exit 0.
    let bad = vibe_message(&run_hook(
        &elsewhere,
        &home,
        &["--host", "vibe"],
        Some(b"not json"),
        &[],
    ));
    assert!(
        bad.contains("c3: hook check failed - invalid hook JSON"),
        "{bad}"
    );
    assert!(bad.contains(VIBE_RULE_PREFIX), "{bad}");

    // inside a C3 child: `{}` and exit 0, even with the Vibe session marker still present.
    let child = run_hook(
        &elsewhere,
        &home,
        &["--host", "vibe"],
        Some(vibe_event(&repo, "startup", None).as_bytes()),
        &[("C3_CHILD", "1"), ("VIBE_SESSION", "1")],
    );
    assert_eq!(child.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&child.stdout).trim(), "{}");

    // the default `c3 hook` is unchanged: plain lines, no JSON envelope, whatever the markers.
    let plain = run_hook(&repo, &home, &[], None, &[("VIBE_SESSION", "1")]);
    let stdout = String::from_utf8_lossy(&plain.stdout);
    assert_eq!(plain.status.code(), Some(0));
    assert!(!stdout.contains("hook_specific_output"), "{stdout}");
    assert!(stdout.contains("codex-consult: "), "{stdout}");

    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn c3_mcp_inside_a_c3_child_stays_read_only_under_vibe_markers() {
    let home = scratch("mcp");
    let mut child = c3_cmd(&home)
        .arg("mcp")
        .env("C3_CHILD", "1")
        .env("VIBE_SESSION", "1")
        .env("VIBE_APP_SERVER_BIN", "app-server-marker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn c3 mcp");
    let mut stdin = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let send = |w: &mut std::process::ChildStdin, v: &Value| {
        w.write_all(v.to_string().as_bytes()).unwrap();
        w.write_all(b"\n").unwrap();
        w.flush().unwrap();
    };
    let recv = |r: &mut BufReader<std::process::ChildStdout>| -> Value {
        let mut line = String::new();
        r.read_line(&mut line).unwrap();
        serde_json::from_str(line.trim()).unwrap_or_else(|e| panic!("bad frame {line:?}: {e}"))
    };
    send(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} }),
    );
    let list = recv(&mut reader);
    let names: Vec<String> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        names,
        vec![
            "c3_providers",
            "c3_roster",
            "c3_status",
            "c3_router_explain",
            "c3_router_replay",
            "c3_findings_list",
            "c3_findings_stats",
            "c3_scoreboard",
            "c3_telemetry_status",
            "c3_index_stats",
            "c3_index_query",
        ]
    );
    send(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": { "name": "c3_finish_task", "arguments": { "status": "done", "message": "x" } } }),
    );
    let refused = recv(&mut reader);
    assert_eq!(refused["result"]["isError"], true, "{refused}");
    assert_eq!(
        refused["result"]["content"][0]["text"],
        "refused inside a C3 child (C3_CHILD is set)"
    );
    drop(stdin);
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn the_plugin_wires_vibe_over_the_shared_skills_without_duplicating_them() {
    let plugin = plugin_dir();
    let read = |rel: &str| -> Value {
        let bytes = std::fs::read(plugin.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("parse {rel}: {e}"))
    };

    // the native manifest: name c3, the c3 namespace (skills load as c3:coordinate etc.), no
    // version of its own (a release has no additional version to bump)
    let manifest = read(".vibe-plugin/plugin.json");
    assert_eq!(manifest["name"], "c3");
    assert_eq!(
        manifest["extensions"]["ai.mistral.vibe"]["toolNamespace"],
        "c3"
    );
    assert!(manifest.get("version").is_none(), "{manifest}");

    // the plugin hook: a session_start hook running `c3 hook --host vibe` (installed as
    // ai.mistral.vibe/hooks.toml under the plugin root)
    let hooks_toml = std::fs::read_to_string(plugin.join(".vibe-plugin/hooks.toml")).unwrap();
    assert!(
        hooks_toml.contains("type = \"session_start\""),
        "{hooks_toml}"
    );
    assert!(
        hooks_toml.contains("command = \"c3 hook --host vibe\""),
        "{hooks_toml}"
    );
    assert!(hooks_toml.contains("[[hooks]]"), "{hooks_toml}");

    // the MCP server: the same stdio `c3 mcp` in Vibe's mcp.json shape
    let mcp = read(".vibe-plugin/mcp.json");
    assert_eq!(
        mcp["$schema"],
        "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json"
    );
    assert_eq!(mcp["mcpServers"]["c3"]["type"], "stdio");
    assert_eq!(mcp["mcpServers"]["c3"]["command"], "c3");
    assert_eq!(mcp["mcpServers"]["c3"]["args"], json!(["mcp"]));
    // Vibe injects VIBE_SESSION only into host shell commands, not into stdio MCP server
    // processes, so the server names its coordinator host explicitly.
    assert_eq!(mcp["mcpServers"]["c3"]["env"]["C3_HOST"], "vibe");

    // the shared skills are referenced, never duplicated: one skills tree, no copy under
    // .vibe-plugin
    assert!(plugin
        .join("skills")
        .join("coordinate")
        .join("SKILL.md")
        .is_file());
    assert!(!plugin.join(".vibe-plugin").join("skills").exists());
    assert!(!plugin.join(".vibe-plugin").join("templates").exists());

    // the other hosts' files are untouched by the Vibe wiring
    let claude = read("hooks/hooks.json");
    let command = claude["hooks"]["SessionStart"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    assert!(!command.contains("vibe"), "{command}");
    for host in [
        ".claude-plugin",
        ".antigravity-plugin",
        ".codex-plugin",
        ".grok-plugin",
        ".kimi-plugin",
        ".zcode-plugin",
    ] {
        assert!(plugin.join(host).is_dir(), "{host}");
    }
    assert!(plugin.join("qwen-extension.json").is_file());
    assert!(plugin.join("mcp_config.json").is_file());
    let rules: Vec<String> = std::fs::read_dir(plugin.join("rules"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(rules, vec!["AGENTS.md".to_string()]);
}
