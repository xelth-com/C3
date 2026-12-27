//! (mcode host) MiniMax Code CLI (`mcode`) as a coordinator host, end to end through the real
//! `c3` binary:
//!
//! - `c3 hook --host mcode`: the SessionStart lines as PLAIN TEXT - a MiniMax Code `SessionStart`
//!   hook adds plain stdout written with exit code 0 as context for the Agent - the workspace from
//!   the event's `cwd`, the event's `source` (only `compact` adds the R30 line; `--source` is the
//!   fallback when the event names none), NOTHING inside a C3 child, a failure line plus the
//!   waiting rule, always exit 0;
//! - `--detach`: the MiniMax Code waiting notice and no R30 `/compact` hint (covered in
//!   compat_wave5);
//! - `c3 mcp` read-only inside a C3 child that still carries MiniMax Code session markers;
//! - the plugin wires MiniMax Code over the shared skills without duplicating them, and the other
//!   hosts' files are untouched.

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
    let p = std::env::temp_dir().join(format!("c3-mcode-{tag}-{}-{nanos}", std::process::id()));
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

/// The `SessionStart` event a MiniMax Code hook receives on stdin: `hook_event_name`,
/// `session_id`, `cwd`, `source`.
fn mcode_event(workspace: &Path, source: &str, cwd: Option<&Path>) -> String {
    let mut v = json!({
        "hook_event_name": "SessionStart",
        "session_id": "s-1",
        "cwd": workspace.to_string_lossy(),
        "source": source,
    });
    if let Some(dir) = cwd {
        v["cwd"] = json!(dir.to_string_lossy());
    }
    v.to_string()
}

const MCODE_RULE_PREFIX: &str = "c3: WAITING RULE (MiniMax Code host).";

/// The hook's plain stdout: no host JSON envelope of any kind.
fn mcode_stdout(out: &Output) -> String {
    assert_eq!(out.status.code(), Some(0), "the hook always exits 0");
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    for envelope in [
        "hookSpecificOutput",
        "hook_specific_output",
        "systemMessage",
        "injectSteps",
    ] {
        assert!(!stdout.contains(envelope), "{envelope} in {stdout}");
    }
    stdout
}

#[test]
fn mcode_hook_prints_plain_context_lines() {
    let work = scratch("hook");
    let elsewhere = work.join("elsewhere");
    let repo = work.join("repo");
    let home = work.join("home");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    init_repo(&repo);

    let msg = mcode_stdout(&run_hook(
        &elsewhere,
        &home,
        &["--host", "mcode"],
        Some(mcode_event(&repo, "startup", None).as_bytes()),
        &[],
    ));
    assert!(msg.contains("codex-consult: "), "{msg}");
    assert!(msg.contains("skill c3:coordinate"), "{msg}");
    assert!(msg.contains(MCODE_RULE_PREFIX), "{msg}");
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

    // the event's own source wins over --source: a startup/resume/clear event never rehydrates,
    // a compact one does
    let identity = [("CODEX_CONSULT_COORDINATOR", "openai :: gpt-5.1")];
    for source in ["startup", "resume", "clear"] {
        let m = mcode_stdout(&run_hook(
            &elsewhere,
            &home,
            &["--host", "mcode", "--source", "compact"],
            Some(mcode_event(&repo, source, None).as_bytes()),
            &identity,
        ));
        assert!(
            !m.contains("after compaction"),
            "source {source} must not rehydrate: {m}"
        );
    }
    let compacted = mcode_stdout(&run_hook(
        &elsewhere,
        &home,
        &["--host", "mcode"],
        Some(mcode_event(&repo, "compact", None).as_bytes()),
        &identity,
    ));
    assert!(
        compacted.contains("after compaction - coordinator openai :: gpt-5.1 recorded"),
        "{compacted}"
    );
    // an event that names no source falls back to --source
    let no_source = json!({
        "hook_event_name": "SessionStart",
        "session_id": "s-1",
        "cwd": repo.to_string_lossy(),
    })
    .to_string();
    let fallback = mcode_stdout(&run_hook(
        &elsewhere,
        &home,
        &["--host", "mcode", "--source", "compact"],
        Some(no_source.as_bytes()),
        &identity,
    ));
    assert!(
        fallback.contains("after compaction - coordinator openai :: gpt-5.1 recorded"),
        "{fallback}"
    );

    // an explicit `cwd` wins over the session's; a missing workspace fails closed with one line
    // and the waiting rule still present.
    let with_cwd = mcode_stdout(&run_hook(
        &elsewhere,
        &home,
        &["--host", "mcode"],
        Some(mcode_event(&elsewhere, "resume", Some(&repo)).as_bytes()),
        &[],
    ));
    assert!(with_cwd.contains("codex-consult: "), "{with_cwd}");
    assert!(with_cwd.contains(MCODE_RULE_PREFIX), "{with_cwd}");

    let missing = work.join("no-such-workspace");
    let failed = mcode_stdout(&run_hook(
        &elsewhere,
        &home,
        &["--host", "mcode"],
        Some(mcode_event(&missing, "startup", Some(&missing)).as_bytes()),
        &[],
    ));
    assert!(
        failed.contains("c3: hook check failed - cannot enter workspace '"),
        "{failed}"
    );
    assert!(
        failed.contains(&format!("{}\n{MCODE_RULE_PREFIX}", c3::hook::GO_AHEAD_RULE)),
        "{failed}"
    );

    // invalid JSON on stdin: the failure path, exit 0.
    let bad = mcode_stdout(&run_hook(
        &elsewhere,
        &home,
        &["--host", "mcode"],
        Some(b"not json"),
        &[],
    ));
    assert!(
        bad.contains("c3: hook check failed - invalid hook JSON"),
        "{bad}"
    );
    assert!(bad.contains(MCODE_RULE_PREFIX), "{bad}");

    // a payload over the 1 MiB cap is refused with the exact line, and the hook still exits 0.
    let too_big = vec![b'a'; 1024 * 1024 + 1];
    let capped = run_hook(&elsewhere, &home, &["--host", "mcode"], Some(&too_big), &[]);
    assert_eq!(capped.status.code(), Some(0));
    let capped_stdout = String::from_utf8_lossy(&capped.stdout).replace("\r\n", "\n");
    assert_eq!(
        capped_stdout.lines().next().unwrap_or(""),
        "c3: hook check failed - stdin exceeds 1 MiB",
        "{capped_stdout}"
    );

    // inside a C3 child: NOTHING on stdout and exit 0, even with the session markers still present.
    let child = run_hook(
        &elsewhere,
        &home,
        &["--host", "mcode"],
        Some(mcode_event(&repo, "startup", None).as_bytes()),
        &[
            ("C3_CHILD", "1"),
            ("__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE", "node.exe"),
            ("__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT", "http://127.0.0.1:1"),
        ],
    );
    assert_eq!(child.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&child.stdout).trim(), "");

    // the default `c3 hook` is unchanged: plain lines, whatever the markers.
    let plain = run_hook(
        &repo,
        &home,
        &[],
        None,
        &[("__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE", "node.exe")],
    );
    let stdout = String::from_utf8_lossy(&plain.stdout);
    assert_eq!(plain.status.code(), Some(0));
    assert!(stdout.contains("codex-consult: "), "{stdout}");

    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn c3_mcp_inside_a_c3_child_stays_read_only_under_mcode_markers() {
    let home = scratch("mcp");
    let mut child = c3_cmd(&home)
        .arg("mcp")
        .env("C3_CHILD", "1")
        .env("__MAVIS_MCODE_TOOLS_RUNTIME_EXECUTABLE", "node.exe")
        .env("__MAVIS_MCODE_TOOLS_BROKER_ENDPOINT", "http://127.0.0.1:1")
        .env("MCODE_AUTH_BROKER_ENDPOINT", "auth-broker-marker")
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
fn the_plugin_wires_mcode_over_the_shared_skills_without_duplicating_them() {
    let plugin = plugin_dir();
    let read = |rel: &str| -> Value {
        let bytes = std::fs::read(plugin.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("parse {rel}: {e}"))
    };

    // the native MiniMax Code manifest: `.minimax-plugin/plugin.json`, name c3 (the skills load as
    // c3:coordinate etc.), the version mirroring the workspace's (bumped at release time)
    let manifest = read(".minimax-plugin/plugin.json");
    assert_eq!(manifest["schemaVersion"], 1);
    assert_eq!(manifest["name"], "c3");
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(manifest["mcpServers"], json!(["c3.mcp.json"]));
    let skills: Vec<String> = manifest["skills"]
        .as_array()
        .expect("skills array")
        .iter()
        .map(|s| s.as_str().expect("skill path").to_string())
        .collect();
    assert_eq!(
        skills,
        vec![
            "skills/consult/SKILL.md",
            "skills/coordinate/SKILL.md",
            "skills/setup-providers/SKILL.md",
            "skills/c3-scout/SKILL.md",
            "skills/c3-fetch/SKILL.md",
        ]
    );
    // every referenced skill is the SHARED one - the plugin root is the repository's plugin/ tree
    for s in &skills {
        assert!(plugin.join(s).is_file(), "{s}");
    }

    // the MCP server: the same stdio `c3 mcp` in MiniMax Code's `*.mcp.json` shape. No C3_HOST
    // override: measured live, MiniMax Code injects its session markers into stdio MCP servers.
    // MiniMax Code resolves `mcpServers` and `skills` as relative paths inside the PACKAGE - the
    // directory that holds `.minimax-plugin/` (Plugin Development and Submission Guide, sections
    // 2 and 3: `research.mcp.json` and `skills/` sit at the package root, the manifest inside
    // `.minimax-plugin/`). So `c3.mcp.json` lives at the package root beside `skills/`, never
    // inside `.minimax-plugin/`.
    let mcp = read("c3.mcp.json");
    assert_eq!(mcp["schemaVersion"], 1);
    assert_eq!(mcp["mcpServers"]["c3"]["type"], "stdio");
    assert_eq!(mcp["mcpServers"]["c3"]["command"], "c3");
    assert_eq!(mcp["mcpServers"]["c3"]["args"], json!(["mcp"]));
    assert!(mcp["mcpServers"]["c3"].get("env").is_none(), "{mcp}");

    // every manifest path resolves from the package root - the base MiniMax Code documents
    for entry in manifest["mcpServers"].as_array().expect("mcpServers array") {
        let p = entry.as_str().expect("mcp path");
        assert!(plugin.join(p).is_file(), "mcpServers {p}");
    }
    assert!(!plugin.join(".minimax-plugin").join("c3.mcp.json").exists());

    // the SessionStart hook config, in the shape of a user/project `hooks.json`
    let hooks = read("hooks/mcode.json");
    assert_eq!(hooks["enabled"], true);
    let handler = &hooks["hooks"]["SessionStart"][0]["hooks"][0];
    assert_eq!(handler["type"], "command");
    assert_eq!(handler["command"], "c3 hook --host mcode");
    assert_eq!(handler["commandWindows"], "c3 hook --host mcode");
    assert!(handler["timeout"].as_u64().unwrap() <= 10, "{handler}");

    // the shared skills and templates are referenced, never duplicated
    assert!(!plugin.join(".minimax-plugin").join("skills").exists());
    assert!(!plugin.join(".minimax-plugin").join("templates").exists());

    // the other hosts' files are untouched by the MiniMax Code wiring
    let claude = read("hooks/hooks.json");
    let command = claude["hooks"]["SessionStart"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    assert!(!command.contains("mcode"), "{command}");
    for host in [
        ".claude-plugin",
        ".antigravity-plugin",
        ".codex-plugin",
        ".grok-plugin",
        ".kimi-plugin",
        ".vibe-plugin",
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
