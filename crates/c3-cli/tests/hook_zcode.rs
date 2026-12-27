//! (zcode host) Z Code as a coordinator host, end to end through the real `c3` binary:
//!
//! - `c3 hook --host zcode`: the SessionStart lines as ONE `hookSpecificOutput` JSON line - the
//!   strict schema Z Code validates a hook's stdout against, where plain text is dropped - with the
//!   workspace of the event as the working directory, the `source` honoured (R30: `compact` restores
//!   the coordinator), `{}` at once inside a C3 child, a failure in the same shape, a pipe that
//!   never closes read as no input, always exit 0; the default `c3 hook` and `--host antigravity`
//!   unchanged under the same markers;
//! - the host read from a Z Code session's markers and from `C3_HOST=zcode`, recorded in the
//!   ledger, and the session's names - the `ZCODE_` prefix and the two `CLAUDE_`-spelled ones -
//!   kept from the reviewer child while the provider's `ZAI_API_KEY` reaches it;
//! - `--detach`: the Z Code waiting notice, and the R30 compaction hint kept (Z Code has
//!   `/compact`);
//! - `c3 mcp` read-only inside a C3 child that carries a Z Code session's markers;
//! - the plugin's wiring: the `.zcode-plugin` manifest over the SHARED skills (nothing duplicated),
//!   `hooks/zcode.json` a valid Z Code hook naming `c3 hook --host zcode`, and Claude Code's own
//!   `hooks/hooks.json` byte for byte what it was - Z Code reads that file too, but takes context
//!   only from JSON, so its plain lines are simply not injected there.
//!
//! Nothing reaches a real provider or intake. The reviewer parts are Windows only (the fake codex
//! is a `.cmd` wrapper around a PowerShell script, as the plugin's `fake-codex3.cmd`).

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

fn c3_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_c3"))
}

/// The repository's `plugin/` directory: the wiring under test.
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
    let p = std::env::temp_dir().join(format!("c3-zcode-{tag}-{}-{nanos}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// The names of every host whose session `c3` could otherwise read from the environment a test
/// runs under - whatever `c3_core::host` lists as a marker: Claude Code, Codex CLI, Antigravity,
/// Kimi Code, Qwen Code, Muse, Z Code - plus the whole `CLAUDE` prefix (Claude Code's non-marker
/// settings too) and the Z.ai provider's. A test that clears them reads the same from a plain
/// shell and from inside any coordinator session.
fn is_host_marker_name(k: &str) -> bool {
    k.starts_with("CLAUDE") || k.starts_with("ZAI_") || c3_core::host::is_host_marker(k)
}

/// A command on this build's `c3` that sees none of the bridge's, the fakes' or C3's own variables
/// and none of the host's markers ([`is_host_marker_name`]); the quiet switches on, `home` as the
/// Codex home (nothing of this machine's configuration is read).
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

/// `c3 hook <args>` in `cwd`, with the event of `stdin_bytes` on stdin (none when `None`).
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

/// The SessionStart event Z Code sends a hook (the keys of its own session code, read live): the
/// workspace as `cwd`, the `source`, the session id under both spellings.
fn zcode_event(cwd: &Path, source: &str) -> String {
    json!({
        "agentName": "main",
        "cwd": cwd.to_string_lossy(),
        "hookEventName": "SessionStart",
        "mode": "build",
        "model": "provider/model",
        "sessionId": "s-1",
        "source": source,
        "timestamp": "2026-12-07T00:00:00.000Z",
        "traceId": "t-1",
        "turnId": 1,
        "agent_type": "main",
        "hook_event_name": "SessionStart",
        "permission_mode": "build",
        "session_id": "s-1",
        "transcript_path": "C:\\t\\transcript.jsonl",
        "transcriptPath": "C:\\t\\transcript.jsonl"
    })
    .to_string()
}

const ZCODE_RULE_PREFIX: &str = "c3: WAITING RULE (Z Code host).";

/// The `additionalContext` of the ONE JSON line `c3 hook --host zcode` printed, checked against
/// the schema Z Code validates a hook's stdout with: exactly `hookSpecificOutput`, naming the event.
fn zcode_context(out: &Output) -> String {
    assert_eq!(out.status.code(), Some(0), "the hook always exits 0");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1, "expected one JSON line, got: {stdout}");
    let line = lines[0];
    let v: Value =
        serde_json::from_str(line).unwrap_or_else(|e| panic!("bad JSON line {line:?}: {e}"));
    assert_eq!(v.as_object().map(|o| o.len()), Some(1), "{v}");
    assert_eq!(
        v["hookSpecificOutput"]["hookEventName"], "SessionStart",
        "{v}"
    );
    v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .expect("additionalContext string")
        .to_string()
}

/// `git -C <repo> <args>`; a failure panics with what git said.
fn git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("git on PATH");
    assert!(
        out.status.success(),
        "git {args:?} failed (exit {:?}): {}",
        out.status.code(),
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

#[test]
fn zcode_hook_prints_the_session_lines_as_one_json_line() {
    let work = scratch("hook");
    let elsewhere = work.join("elsewhere");
    let repo = work.join("repo");
    let home = work.join("home");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    init_repo(&repo);

    // The event names the workspace; the hook was started elsewhere (as a host that starts it in
    // its own directory would).
    let msg = zcode_context(&run_hook(
        &elsewhere,
        &home,
        &["--host", "zcode"],
        Some(zcode_event(&repo, "startup").as_bytes()),
        &[],
    ));
    let mut lines: Vec<&str> = msg.lines().collect();
    let rule = lines.pop().expect("the waiting rule");
    assert!(rule.starts_with(ZCODE_RULE_PREFIX), "{rule}");
    assert!(rule.contains("Do not poll in a loop"), "{rule}");
    assert!(msg.contains("codex-consult: "), "{msg}");
    assert!(
        msg.contains("codex-consult: coordinator rules - skill c3:coordinate (or "),
        "{msg}"
    );
    // the hook's own cap holds for every computed line (the appended rule is not capped)
    for l in lines {
        assert!(l.chars().count() <= 400, "{l}");
    }
    // the default pointer command, in the form both of Z Code's shells run: this build's binary
    let exe = c3_bin();
    if cfg!(windows) {
        assert!(
            msg.contains(&format!(
                "(or \"{}\" consult --explain coordinate)",
                exe.display()
            )),
            "{msg}"
        );
    } else {
        assert!(
            msg.contains(&format!(
                "(or '{}' consult --explain coordinate)",
                exe.display()
            )),
            "{msg}"
        );
    }
    // none of the other hosts' means
    assert!(!msg.contains("ScheduleWakeup"), "{msg}");
    assert!(!msg.contains("run_command"), "{msg}");
    assert!(!msg.contains("skill codex-consult:coordinate"), "{msg}");

    // (R30) a compaction restores the coordinator from its record: with an identity on record,
    // for the `compact` source only
    let identity = [("CODEX_CONSULT_COORDINATOR", "openai :: gpt-5.1")];
    let compact = zcode_context(&run_hook(
        &elsewhere,
        &home,
        &["--host", "zcode"],
        Some(zcode_event(&repo, "compact").as_bytes()),
        &identity,
    ));
    assert!(
        compact.contains("after compaction - coordinator openai :: gpt-5.1 recorded"),
        "{compact}"
    );
    let startup = zcode_context(&run_hook(
        &elsewhere,
        &home,
        &["--host", "zcode"],
        Some(zcode_event(&repo, "startup").as_bytes()),
        &identity,
    ));
    assert!(!startup.contains("after compaction"), "{startup}");
    // `--source` is the fallback only: it counts when the event names no source (or none the hook
    // knows), and the event wins where it names one
    for (event_source, flag, restored) in [
        ("", "compact", true),
        ("later-source", "compact", true),
        ("", "", false),
        ("later-source", "", false),
        ("compact", "startup", true),
        ("startup", "compact", false),
    ] {
        let out = run_hook(
            &elsewhere,
            &home,
            &["--host", "zcode", "--source", flag],
            Some(zcode_event(&repo, event_source).as_bytes()),
            &identity,
        );
        let m = zcode_context(&out);
        assert_eq!(
            m.contains("after compaction - coordinator openai :: gpt-5.1 recorded"),
            restored,
            "event source {event_source:?}, --source {flag:?}: {m}"
        );
    }

    // Inside a C3 child (a reviewer or a worker this bridge started): {} at once.
    let child = run_hook(
        &elsewhere,
        &home,
        &["--host", "zcode"],
        Some(zcode_event(&repo, "startup").as_bytes()),
        &[("C3_CHILD", "1")],
    );
    assert_eq!(child.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&child.stdout).trim(), "{}");

    // No event at all: the lines, no failure.
    let bare = zcode_context(&run_hook(&repo, &home, &["--host", "zcode"], None, &[]));
    assert!(bare.starts_with("codex-consult: "), "{bare}");
    assert!(!bare.contains("hook check failed"), "{bare}");

    // Failures travel in the same shape, exit 0: a workspace that does not exist, text that is
    // not JSON, JSON that is not an object, a pipe over 1 MiB.
    let missing = work.join("no-such-workspace");
    for (stdin, why) in [
        (
            zcode_event(&missing, "startup"),
            "c3: hook check failed - cannot enter workspace '",
        ),
        (
            "{not-json".to_string(),
            "c3: hook check failed - invalid hook JSON: ",
        ),
        (
            "[1,2]".to_string(),
            "c3: hook check failed - hook input must be a JSON object",
        ),
    ] {
        let msg = zcode_context(&run_hook(
            &elsewhere,
            &home,
            &["--host", "zcode"],
            Some(stdin.as_bytes()),
            &[],
        ));
        assert!(msg.starts_with(why), "{msg}");
    }
    let too_big = vec![b'a'; 1024 * 1024 + 1];
    let msg = zcode_context(&run_hook(
        &elsewhere,
        &home,
        &["--host", "zcode"],
        Some(&too_big),
        &[],
    ));
    assert_eq!(msg, "c3: hook check failed - stdin exceeds 1 MiB");

    // A pipe that never closes is no input: the hook does not wait on its host.
    let mut open = c3_cmd(&home);
    open.args(["hook", "--host", "zcode"])
        .current_dir(&repo)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let start = std::time::Instant::now();
    let mut held = open.spawn().expect("spawn open-pipe c3 hook");
    let open_stdin = held.stdin.take();
    let open_out = held.wait_with_output().expect("wait open-pipe hook");
    drop(open_stdin);
    assert!(
        start.elapsed() < std::time::Duration::from_secs(5),
        "the open-pipe hook waited {:?}",
        start.elapsed()
    );
    assert!(
        zcode_context(&open_out).starts_with("codex-consult: "),
        "{open_out:?}"
    );

    // The default `c3 hook` (what the wrapper scripts call) stays plain text under a Z Code
    // session's markers - the host is named by `--host zcode`, never guessed from the environment,
    // so a Claude Code that a Z Code shell started keeps its own lines - and `--host antigravity`
    // keeps its own shape with the same event.
    let markers = [("ZCODE_SESSION_ID", "z-1"), ("ZCODE_PROJECT_DIR", "C:\\w")];
    let default = run_hook(&repo, &home, &[], None, &markers);
    assert_eq!(default.status.code(), Some(0));
    let default_stdout = String::from_utf8_lossy(&default.stdout);
    assert!(
        !default_stdout.trim_start().starts_with('{'),
        "the default hook must stay plain text: {default_stdout}"
    );
    assert!(
        default_stdout.contains("codex-consult:"),
        "{default_stdout}"
    );
    let agy: Value = serde_json::from_str(
        String::from_utf8_lossy(
            &run_hook(
                &elsewhere,
                &home,
                &["--host", "antigravity"],
                Some(zcode_event(&repo, "startup").as_bytes()),
                &[],
            )
            .stdout,
        )
        .trim(),
    )
    .unwrap();
    let agy_msg = agy["injectSteps"][0]["systemMessage"]["systemMessage"]
        .as_str()
        .unwrap();
    assert!(
        agy_msg.contains("c3: WAITING RULE (Antigravity host)."),
        "{agy_msg}"
    );

    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn c3_mcp_inside_a_c3_child_stays_read_only_under_zcode_markers() {
    let home = scratch("mcp");
    let mut child = c3_cmd(&home)
        .arg("mcp")
        .env("C3_CHILD", "1")
        .env("ZCODE_SESSION_ID", "z-1")
        .env("ZCODE_PROJECT_DIR", home.to_string_lossy().to_string())
        .env("CLAUDE_PROJECT_DIR", home.to_string_lossy().to_string())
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
    send(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": { "name": "c3_status", "arguments": { "wait": true } } }),
    );
    let waited = recv(&mut reader);
    assert_eq!(waited["result"]["isError"], true, "{waited}");
    drop(stdin);
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&home);
}

/// The plugin packages Z Code from the SAME tree as the other hosts: a manifest in Z Code's own
/// directory (probed before `.claude-plugin/`, which Claude Code alone reads) over the shared
/// skills, a Z Code hook, and Antigravity's MCP config; nothing of the skills or the templates is
/// copied, no Z Code file stands in `rules/` (Antigravity validates that whole directory), and the
/// other hosts' configs are as they were.
#[test]
fn the_plugin_wires_zcode_over_the_shared_skills_and_configs() {
    let plugin = plugin_dir();
    let read = |rel: &str| -> Value {
        let bytes =
            std::fs::read(plugin.join(rel)).unwrap_or_else(|e| panic!("read plugin/{rel}: {e}"));
        serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("parse plugin/{rel}: {e}"))
    };
    let entries = |rel: &str| -> Vec<String> {
        std::fs::read_dir(plugin.join(rel))
            .unwrap_or_else(|e| panic!("list plugin/{rel}: {e}"))
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect()
    };
    let manifest = read(".zcode-plugin/plugin.json");
    assert_eq!(manifest["name"], "c3", "{manifest}");

    // the shared skills: named by the manifest, never copied
    assert_eq!(manifest["skills"], "./skills", "{manifest}");
    assert!(plugin
        .join("skills")
        .join("coordinate")
        .join("SKILL.md")
        .is_file());
    assert!(!plugin.join(".zcode-plugin").join("skills").exists());
    assert!(!plugin.join(".zcode-plugin").join("templates").exists());

    // the hook and the MCP server: config files INSIDE the plugin root (Z Code refuses a
    // component path that escapes it), each present
    for (field, file) in [
        ("hooks", "./hooks/zcode.json"),
        ("mcpServers", "./mcp_config.json"),
    ] {
        assert_eq!(manifest[field], file, "{manifest}");
        assert!(plugin.join(file).is_file(), "plugin/{file}");
    }
    for key in ["skills", "hooks", "mcpServers"] {
        let p = manifest[key].as_str().unwrap();
        assert!(
            !p.starts_with('/') && !p.starts_with('\\') && !p.contains("..") && !p.contains(':'),
            "plugin/{key} must be a path inside the plugin: {p}"
        );
    }
    // like Kimi's, the manifest carries no version of its own: a release bumps the versions
    // Claude Code and Antigravity read, and nothing here can go stale
    assert!(manifest.get("version").is_none(), "{manifest}");

    // the whole of Z Code's directory is that one file, and `rules/` holds no Z Code document
    let mut zcode_dir = entries(".zcode-plugin");
    zcode_dir.sort();
    assert_eq!(zcode_dir, vec!["plugin.json"]);
    let rules = entries("rules");
    assert!(
        !rules
            .iter()
            .any(|n| n.to_ascii_lowercase().contains("zcode")),
        "a Z Code file in plugin/rules/: {rules:?}"
    );

    // the MCP server is Antigravity's own config, shared
    let mcp = read("mcp_config.json");
    assert_eq!(
        mcp["mcpServers"]["c3"],
        json!({ "command": "c3", "args": ["mcp"] })
    );

    // the hook: one entry of Z Code's strict schema (no key it would refuse), a `process` - an
    // argument vector with no shell, the same under Git Bash and under cmd.exe - for every source
    // Z Code names, calling this bridge's own Z Code hook
    let hooks = read("hooks/zcode.json");
    let groups = hooks["hooks"]["SessionStart"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{hooks}");
    assert_eq!(hooks["hooks"].as_object().unwrap().len(), 1, "{hooks}");
    let sources: Vec<&str> = groups[0]["matcher"].as_str().unwrap().split('|').collect();
    assert_eq!(sources, vec!["startup", "resume", "clear", "compact"]);
    let hook_entries = groups[0]["hooks"].as_array().unwrap();
    assert_eq!(hook_entries.len(), 1, "{hooks}");
    let hook = &hook_entries[0];
    assert_eq!(hook["type"], "process", "{hook}");
    assert_eq!(hook["command"], "c3", "{hook}");
    assert_eq!(hook["args"], json!(["hook", "--host", "zcode"]), "{hook}");
    assert!(hook["timeoutMs"].as_u64().is_some_and(|ms| ms > 0));
    for key in hook.as_object().unwrap().keys() {
        assert!(
            [
                "type",
                "command",
                "enabled",
                "args",
                "timeoutMs",
                "statusMessage",
                "onError"
            ]
            .contains(&key.as_str()),
            "a key Z Code's hook schema refuses: {key}"
        );
    }

    // Antigravity's config is as it was
    let agy_hooks = read("hooks.json");
    assert_eq!(
        agy_hooks["c3-session"]["SessionStart"][0]["command"],
        "c3 hook --host antigravity"
    );
    assert_eq!(
        agy_hooks["c3-session"]["SessionStart"][0]["type"],
        "command"
    );

    // Claude Code's hook config is Claude Code's, untouched. Z Code loads a plugin's
    // `hooks/hooks.json` by convention as well, but takes context only from a JSON line, so the
    // plain lines this hook prints are not injected there; the Z Code hook above does that work.
    // No cross-shell guard may be added here: `@rem ...; ...` comments the whole line out under
    // cmd.exe and is a command not found under a POSIX shell - it breaks Claude Code's hook.
    let claude_hooks = read("hooks/hooks.json");
    let group = &claude_hooks["hooks"]["SessionStart"][0];
    assert_eq!(group["matcher"], "startup|resume|compact", "{group}");
    let claude_hook = &group["hooks"][0];
    assert_eq!(claude_hook["type"], "command", "{claude_hook}");
    let command = claude_hook["command"].as_str().unwrap();
    assert!(
        command.starts_with("if command -v pwsh >/dev/null 2>&1; then "),
        "{command}"
    );
    for name in ["c3-hook.ps1", "c3-hook.sh"] {
        assert!(command.contains(name), "{command}");
    }
    for foreign in ["@rem", "ZCODE", "zcode", "exit 0"] {
        assert!(
            !command.contains(foreign),
            "Claude Code's hook carries {foreign:?}: {command}"
        );
    }
}

// ------------------------------------------------------------------ the reviewer child
//
// Windows only: the fake codex is a `.cmd` wrapper around a PowerShell script.

#[cfg(windows)]
mod reviewer {
    use super::*;

    const FAKE_CMD: &str = "@echo off\r\nset \"FAKE_CODEX_ARGS=%*\"\r\npowershell -NoProfile -ExecutionPolicy Bypass -File \"%~dp0fake-codex.ps1\"\r\nexit /b %ERRORLEVEL%\r\n";

    /// `--version`, `login status`, and an exec turn that copies `FAKE_CODEX_REPLY` to the `-o`
    /// file - after writing the NAMES of the variables it sees to `FAKE_ENV_NAMES` (names only:
    /// no value of this machine's environment is ever written).
    const FAKE_PS1: &str = r#"$ErrorActionPreference = 'Stop'
$raw = [string]$env:FAKE_CODEX_ARGS
if ($raw -match '--version') { Write-Output 'codex-cli 0.155.1-fake'; exit 0 }
if ($raw -match '^\s*login\s+status(\s|$)') { [Console]::Error.WriteLine('Logged in using ChatGPT'); exit 0 }
$o = $null
if ($raw -match '(?:^| )-o (?:"([^"]+)"|(\S+))') { $o = $(if ($Matches[1]) { $Matches[1] } else { $Matches[2] }) }
$null = [Console]::In.ReadToEnd()
if ($env:FAKE_ENV_NAMES) { [IO.File]::WriteAllLines($env:FAKE_ENV_NAMES, @(Get-ChildItem env: | ForEach-Object { $_.Name })) }
$tid = [guid]::NewGuid().ToString()
[Console]::Out.Write("{""type"":""thread.started"",""thread_id"":""$tid""}`n")
[Console]::Out.Write("{""type"":""turn.started""}`n")
if ($o -and $env:FAKE_CODEX_REPLY) { [IO.File]::Copy($env:FAKE_CODEX_REPLY, $o, $true) }
[Console]::Out.Write("{""type"":""turn.completed"",""usage"":{""input_tokens"":1000,""cached_input_tokens"":200,""output_tokens"":300}}`n")
exit 0
"#;

    const ADVISE: &str = r#"{"schema_version":"1","verdict":"ADVISE","verdict_reason":"r","reply_markdown":"m","findings":[],"prior_findings":[],"unproven":[],"first_run_checklist":[]}"#;

    struct Env {
        work: PathBuf,
        repo: PathBuf,
        home: PathBuf,
        fake: PathBuf,
        reply: PathBuf,
        /// Where the fake writes the variable names it saw.
        names: PathBuf,
    }

    fn setup(tag: &str) -> Env {
        let work = scratch(tag);
        let repo = work.join("repo");
        init_repo(&repo);
        let home = work.join("home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("config.toml"), "model = \"gpt-5.1\"\n").unwrap();
        let fake = work.join("fake-codex.cmd");
        std::fs::write(&fake, FAKE_CMD).unwrap();
        std::fs::write(work.join("fake-codex.ps1"), FAKE_PS1).unwrap();
        let reply = work.join("advise.json");
        std::fs::write(&reply, ADVISE).unwrap();
        let names = work.join("env-names.txt");
        Env {
            work,
            repo,
            home,
            fake,
            reply,
            names,
        }
    }

    impl Env {
        /// `c3 consult --task t --prompt x <extra>` in the repo, telemetry off, test mode on.
        fn consult(&self, extra: &[&str], env: &[(&str, &str)]) -> Output {
            let mut cmd = c3_cmd(&self.home);
            cmd.current_dir(&self.repo)
                .env("HOME", self.work.join("userhome"))
                .env("USERPROFILE", self.work.join("userhome"))
                .env("CODEX_CONSULT_EXE", &self.fake)
                .env("CODEX_CONSULT_ROSTER", "none")
                .env("CODEX_CONSULT_HEALTH", "none")
                .env("CODEX_CONSULT_TEST_MODE", "1")
                .env("FAKE_CODEX_REPLY", &self.reply);
            for (k, v) in env {
                cmd.env(k, v);
            }
            cmd.args(["consult", "--task", "t", "--prompt", "x"])
                .args(extra)
                .output()
                .expect("run c3 consult")
        }

        fn ledger(&self) -> String {
            std::fs::read_to_string(self.repo.join(".collab").join("t").join("sessions.json"))
                .expect("the ledger")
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

    /// The session of a Z Code coordinator as the bridge sees it: the session id and the
    /// workspace under both spellings, a plugin root, and the provider's key.
    const ZCODE_SESSION: [(&str, &str); 7] = [
        ("ZCODE_SESSION_ID", "seed-zcode-session"),
        ("ZCODE_PROJECT_DIR", "C:\\w"),
        ("ZCODE_PLUGIN_ROOT", "C:\\p"),
        ("CLAUDE_CODE_SESSION_ID", "seed-zcode-session"),
        ("CLAUDE_PROJECT_DIR", "C:\\w"),
        ("CLAUDE_SESSION_ID", "seed-zcode-session"),
        ("ZAI_API_KEY", "seed-zai-key"),
    ];

    #[test]
    fn zcode_markers_record_the_host_and_stay_off_the_reviewer_child() {
        let e = setup("markers");
        let names_file = e.names.to_string_lossy().to_string();
        let mut env: Vec<(&str, &str)> = ZCODE_SESSION.to_vec();
        env.push(("CLAUDE_PLUGIN_ROOT", "C:\\p"));
        env.push(("FAKE_ENV_NAMES", &names_file));
        // (0.2.16, W1-7) the coordinator's host override, in another case: read, then kept off
        // the child; (W1-3) an operator's Z Code setting under the swept prefix reaches it
        env.push(("C3_HOST", "ZCode"));
        env.push(("ZCODE_DATA_BASE_DIR", "C:\\zdata"));
        let o = e.consult(&["--reply-name", "zc"], &env);
        assert_eq!(o.status.code(), Some(0), "{}", text(&o));

        // the ledger: the host read from the markers, its names scrubbed, the rest kept
        let ledger = e.ledger();
        let v: Value = serde_json::from_str(&ledger).unwrap();
        let entry = v["codex"]["consults"].as_array().unwrap().last().unwrap();
        assert_eq!(entry["coordinator"]["host"], "zcode");
        assert_eq!(entry["coordinator"]["host_by"], "markers");
        assert_eq!(entry["coordinator"]["source"], "inferred");
        let scrubbed: Vec<&str> = entry["child_env_scrubbed"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|x| x.as_str())
            .collect();
        for name in [
            "ZCODE_SESSION_ID",
            "ZCODE_PROJECT_DIR",
            "ZCODE_PLUGIN_ROOT",
            "CLAUDE_CODE_SESSION_ID",
            "CLAUDE_PROJECT_DIR",
            "CLAUDE_SESSION_ID",
            "C3_HOST",
        ] {
            assert!(
                scrubbed.contains(&name),
                "{name} must be scrubbed: {scrubbed:?}"
            );
        }
        assert!(
            !scrubbed.contains(&"ZCODE_DATA_BASE_DIR"),
            "the operator's Z Code setting is no marker: {scrubbed:?}"
        );
        assert!(
            !scrubbed.contains(&"ZAI_API_KEY"),
            "the provider's key is the operator's: {scrubbed:?}"
        );
        assert!(
            !scrubbed.contains(&"CLAUDE_PLUGIN_ROOT"),
            "the plugin root is the operator's: {scrubbed:?}"
        );

        // the reviewer child itself: none of the session's names, the provider's key and the
        // plugin root (the operator's, never markers), C3's mark
        let seen = std::fs::read_to_string(&e.names).expect("the fake wrote the names it saw");
        let seen: Vec<String> = seen
            .lines()
            .map(|l| l.trim().to_ascii_uppercase())
            .collect();
        for name in [
            "ZCODE_SESSION_ID",
            "ZCODE_PROJECT_DIR",
            "ZCODE_PLUGIN_ROOT",
            "CLAUDE_CODE_SESSION_ID",
            "CLAUDE_PROJECT_DIR",
            "CLAUDE_SESSION_ID",
            "C3_HOST",
        ] {
            assert!(
                !seen.iter().any(|l| l == name),
                "the reviewer inherited {name}: {seen:?}"
            );
        }
        assert!(
            seen.iter().any(|l| l == "ZCODE_DATA_BASE_DIR"),
            "the operator's Z Code setting must reach the child"
        );
        assert!(
            seen.iter().any(|l| l == "ZAI_API_KEY"),
            "the provider's key must reach the child"
        );
        assert!(
            seen.iter().any(|l| l == "CLAUDE_PLUGIN_ROOT"),
            "the plugin root is the operator's and must reach the child"
        );
        assert!(
            seen.iter().any(|l| l == "C3_CHILD"),
            "every child C3 starts is marked"
        );

        // a seeded value reaches neither the console nor the ledger
        assert!(!text(&o).contains("seed-"), "{}", text(&o));
        assert!(!ledger.contains("seed-"), "the ledger carries a value");

        // `C3_HOST` names the host without a marker, wins over one, and lets it go
        for (env, host, source) in [
            (vec![("C3_HOST", "zcode")], "zcode", "inferred"),
            // (0.2.16, W1-7) in any case, the spaces around it ignored
            (vec![("C3_HOST", " ZCode ")], "zcode", "inferred"),
            (
                vec![("C3_HOST", "zcode"), ("ZCODE_SESSION_ID", "z-1")],
                "zcode",
                "inferred",
            ),
            (
                vec![("C3_HOST", "unknown"), ("ZCODE_SESSION_ID", "z-1")],
                "unknown",
                "none",
            ),
            // the innermost host is the coordinator: a Claude Code's marker may be inherited
            (
                vec![("ZCODE_SESSION_ID", "z-1"), ("CLAUDECODE", "1")],
                "zcode",
                "inferred",
            ),
            // the workspace root alone is a Z Code session too (a plugin's MCP server gets it,
            // and no session id); another `ZCODE_` name alone is not
            (
                vec![
                    ("ZCODE_PROJECT_DIR", "C:\\w"),
                    ("KIMI_CODE_SESSION_ID", "k-1"),
                ],
                "zcode",
                "inferred",
            ),
            (vec![("ZCODE_HTTP_PROXY", "h:1")], "unknown", "none"),
        ] {
            let o = e.consult(&["--dry-run"], &env);
            assert_eq!(o.status.code(), Some(0), "{}", text(&o));
            let out = text(&o);
            let line = out
                .lines()
                .find(|l| l.starts_with("coordinator :"))
                .unwrap_or_default();
            assert!(
                line.ends_with(&format!(
                    "; host {host} (inferred, a hint); source {source}"
                )),
                "{line}"
            );
        }
        let _ = std::fs::remove_dir_all(&e.work);
    }

    #[test]
    fn zcode_detach_prints_its_notice_and_keeps_the_compaction_hint() {
        let e = setup("detach");
        let o = e.consult(
            &["--detach", "--reply-name", "d1"],
            &[("ZCODE_SESSION_ID", "z-1")],
        );
        let stderr = String::from_utf8_lossy(&o.stderr).to_string();
        assert_eq!(o.status.code(), Some(0), "{}", text(&o));
        assert!(
            stderr.contains("waiting rule (Z Code):"),
            "expected the Z Code waiting notice on stderr: {stderr}"
        );
        assert!(
            stderr.contains("outlives this command"),
            "the notice must say what was measured - a detached child outlives its command: {stderr}"
        );
        assert!(
            stderr.contains("--wait as a background command"),
            "{stderr}"
        );
        // (R30) Z Code has `/compact`: the hint stays, unlike under Antigravity
        assert!(
            stderr.contains("compact now (wave boundary): /compact keep the task t"),
            "{stderr}"
        );
        for other in [
            "ScheduleWakeup",
            "waiting rule (Antigravity)",
            "NotificationTimeoutSeconds",
            "waiting rule (Kimi Code)",
            "automatic completion notification",
        ] {
            assert!(
                !stderr.contains(other),
                "{other:?} borrowed from another host: {stderr}"
            );
        }

        // `C3_HOST` still decides: Antigravity's notice, no compaction hint (another repository:
        // a task holds one detached run at a time)
        let e = setup("detach-override");
        let o = e.consult(
            &["--detach", "--reply-name", "d1"],
            &[("ZCODE_SESSION_ID", "z-1"), ("C3_HOST", "antigravity")],
        );
        let stderr = String::from_utf8_lossy(&o.stderr).to_string();
        assert_eq!(o.status.code(), Some(0), "{}", text(&o));
        assert!(stderr.contains("waiting rule (Antigravity):"), "{stderr}");
        assert!(!stderr.contains("compact now"), "{stderr}");
    }
}
