//! Spawns the real `c3 mcp` stdio server and drives a short JSON-RPC session:
//! `initialize`, `tools/list`, and two read-only `tools/call`s.
//!
//! This test lives in `c3-cli` (the crate that builds the `c3` binary) so cargo builds the binary
//! with the test's own feature set and hands its path to the test through `CARGO_BIN_EXE_c3`. The
//! test therefore never depends on whatever stale `c3` happens to lie in `target/debug`.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::{json, Value};

/// The `c3` executable cargo built for this test (never a stale on-disk binary).
fn c3_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_c3"))
}

/// (0.2.16) `c3` without the child mark and role this suite may itself run under (a `c3 work`
/// worker running the tests carries both); the tests that need the mark set it explicitly.
fn c3_command() -> Command {
    let mut cmd = Command::new(c3_bin());
    cmd.env_remove("C3_CHILD").env_remove("C3_CHILD_ROLE");
    cmd
}

/// (0.2.5 R5, F19-5) Hostile `rev` / `diff` values sent through the MCP tool are refused by the
/// tool itself - with the CLI's own refusal text, before any `c3 consult` (and so any git process)
/// starts: a value that would be a git option (`--output=<file>` would create that file), `-c`, a
/// value with a line break or a control character.
#[test]
fn mcp_consult_refuses_hostile_rev_and_diff_before_anything_starts() {
    let work = std::env::temp_dir().join(format!(
        "c3-mcp-hostile-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&work).unwrap();
    let marker = work.join("git-option-honoured.txt");
    let marker_s = marker.to_string_lossy().to_string();
    let mut child = c3_command()
        .arg("mcp")
        .current_dir(&work)
        .env("CODEX_CONSULT_TELEMETRY", "off")
        .env("C3_PRIORS", "off")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn c3 mcp");
    let mut stdin = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut call = |id: i64, key: &str, val: &str| -> Value {
        let mut arguments = json!({
            "task": "t", "purpose": "framing", "brief": "brief.md", "prompt": "p",
            "reply_name": "r" });
        arguments[key] = Value::String(val.to_string());
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": "c3_consult", "arguments": arguments } });
        stdin.write_all(msg.to_string().as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        serde_json::from_str(line.trim()).unwrap_or_else(|e| panic!("bad frame {line:?}: {e}"))
    };
    let output_opt = format!("--output={marker_s}");
    let cases: Vec<(&str, &str, &str)> = vec![
        ("rev", output_opt.as_str(), "-Rev '"),
        ("rev", "-c", "-Rev '"),
        ("rev", "HEAD\nx", "-Rev '"),
        ("rev", "HEAD\u{1}x", "-Rev '"),
        ("diff", output_opt.as_str(), "-Diff '"),
        ("diff", "-c", "-Diff '"),
        ("diff", "HEAD~1..HEAD\nx", "-Diff '"),
    ];
    for (i, (key, val, lead)) in cases.iter().enumerate() {
        let r = call(10 + i as i64, key, val);
        assert_eq!(r["result"]["isError"], true, "{key}={val:?}: {r}");
        let text = r["result"]["content"][0]["text"].as_str().unwrap_or("");
        assert!(
            text.starts_with(lead) && text.contains("must be"),
            "{key}={val:?} was not refused by the tool itself: {text}"
        );
    }
    drop(stdin);
    let _ = child.wait();
    assert!(!marker.exists(), "a value reached git as an option");
    assert!(
        !work.join(".collab").exists(),
        "a consultation was started for a refused value"
    );
    let _ = std::fs::remove_dir_all(&work);
}

fn git(repo: &std::path::Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .expect("git on PATH");
    assert!(o.status.success(), "git {args:?} failed");
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// (0.2.5) `c3_finish_task` takes `allow_secret` with the CLI's meaning: a staged file with a
/// secret-shaped value refuses the commit (the file and the kind named, nothing committed); the same
/// call naming that file in `allow_secret` commits it.
#[test]
fn mcp_finish_task_lets_an_allowed_secret_file_through() {
    let work = std::env::temp_dir().join(format!(
        "c3-mcp-allow-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "-q"]);
    git(&work, &["config", "user.email", "t@example.com"]);
    git(&work, &["config", "user.name", "Test"]);
    git(&work, &["config", "commit.gpgsign", "false"]);
    std::fs::write(work.join(".gitignore"), ".c3/\n").unwrap();
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-qm", "init"]);
    std::fs::write(work.join("cfg.txt"), "password = \"hunter2hunter2\"\n").unwrap();
    let home = work.join("codex-home");
    std::fs::create_dir_all(&home).unwrap();
    let mut child = c3_command()
        .arg("mcp")
        .current_dir(&work)
        .env("CODEX_HOME", &home)
        .env("C3_CONFIG", "none")
        .env("C3_CI_CHECK", "off")
        .env("C3_BRANCH_CHECK", "off")
        .env("CODEX_CONSULT_TELEMETRY", "off")
        .env("C3_PRIORS", "off")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn c3 mcp");
    let mut stdin = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut call = |id: i64, arguments: Value| -> Value {
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": "c3_finish_task", "arguments": arguments } });
        stdin.write_all(msg.to_string().as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        serde_json::from_str(line.trim()).unwrap_or_else(|e| panic!("bad frame {line:?}: {e}"))
    };
    let r = call(
        1,
        json!({ "status": "done", "message": "chore: allowed secret", "add": ["cfg.txt"] }),
    );
    assert_eq!(r["result"]["isError"], true, "{r}");
    let text = r["result"]["content"][0]["text"].as_str().unwrap_or("");
    assert!(text.contains("cfg.txt: assignment"), "{text}");
    assert!(!text.contains("hunter2"), "the value was printed: {text}");
    assert_eq!(git(&work, &["log", "-1", "--pretty=%s"]), "init");
    let r = call(
        2,
        json!({ "status": "done", "message": "chore: allowed secret",
            "add": ["cfg.txt"], "allow_secret": ["cfg.txt"] }),
    );
    assert_eq!(r["result"]["isError"], false, "{r}");
    assert_eq!(
        git(&work, &["log", "-1", "--pretty=%s"]),
        "chore: allowed secret"
    );
    assert_eq!(git(&work, &["ls-files", "cfg.txt"]), "cfg.txt");
    drop(stdin);
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&work);
}

/// The variables a stdio MCP server started by Vibe 3.2.1 gets (the MCP SDK's fixed inherited list;
/// Vibe adds only the server's own `env`, here `C3_HOST`): `C3_CHILD` never arrives.
fn vibe_server_environment() -> Vec<(String, String)> {
    let names: &[&str] = if cfg!(windows) {
        &[
            "APPDATA",
            "HOMEDRIVE",
            "HOMEPATH",
            "LOCALAPPDATA",
            "PATH",
            "PATHEXT",
            "PROCESSOR_ARCHITECTURE",
            "SYSTEMDRIVE",
            "SYSTEMROOT",
            "TEMP",
            "USERNAME",
            "USERPROFILE",
        ]
    } else {
        &["HOME", "LOGNAME", "PATH", "SHELL", "TERM", "USER"]
    };
    let mut env: Vec<(String, String)> = names
        .iter()
        .filter_map(|n| std::env::var(n).ok().map(|v| (n.to_string(), v)))
        .collect();
    env.push(("C3_HOST".into(), "vibe".into()));
    env
}

/// `tools/list` of a `c3 mcp` started in `cwd` with exactly `env`, and - `consult` - the reply to a
/// `c3_consult` call (`Value::Null` without).
fn mcp_tools_and_consult_reply(
    cwd: &std::path::Path,
    env: &[(String, String)],
    consult: bool,
) -> (Vec<String>, Value) {
    let mut cmd = Command::new(c3_bin());
    cmd.arg("mcp")
        .current_dir(cwd)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().expect("spawn c3 mcp");
    let mut stdin = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut rpc = |msg: Value| -> Value {
        stdin.write_all(msg.to_string().as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        serde_json::from_str(line.trim()).unwrap_or_else(|e| panic!("bad frame {line:?}: {e}"))
    };
    let list = rpc(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} }));
    let names: Vec<String> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    let reply = if consult {
        rpc(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": { "name": "c3_consult", "arguments": {
                "task": "t", "purpose": "framing", "brief": "brief.md", "prompt": "p",
                "reply_name": "r" } } }))
    } else {
        Value::Null
    };
    drop(stdin);
    let _ = child.wait();
    (names, reply)
}

/// (0.2.16, W1-1) Vibe starts a stdio MCP server with a fixed environment, so `C3_CHILD` never
/// reaches a `c3 mcp` a Vibe reviewer loads. The server's working directory decides then: in one of
/// C3's throwaway reviewer worktrees (or a folder below it) it lists only the ten read-only tools and
/// refuses `c3_consult` naming that reason; in a worktree the operator made by hand it is a
/// coordinator's server and lists every tool.
#[test]
fn mcp_in_a_throwaway_worktree_is_reduced_without_c3_child() {
    let base = std::env::temp_dir().join(format!(
        "c3-mcp-wt-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let repo = base.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "t@example.com"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "commit.gpgsign", "false"]);
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    std::fs::create_dir_all(repo.join("sub")).unwrap();
    std::fs::write(repo.join("sub").join("b.txt"), "b\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "init"]);
    let throwaway = base.join("c3-kimi-wt-0123456789abcdef0123456789abcdef");
    let by_hand = base.join("x");
    for wt in [&throwaway, &by_hand] {
        git(
            &repo,
            &["worktree", "add", "--detach", "-q", &wt.to_string_lossy()],
        );
    }
    let env = vibe_server_environment();
    assert!(!env.iter().any(|(k, _)| k.eq_ignore_ascii_case("C3_CHILD")));
    for cwd in [throwaway.clone(), throwaway.join("sub")] {
        let (names, reply) = mcp_tools_and_consult_reply(&cwd, &env, true);
        assert_eq!(names.len(), 11, "{}: {names:?}", cwd.display());
        for hidden in [
            "c3_consult",
            "c3_panel",
            "c3_finish_task",
            "c3_fail_task",
            "c3_manifest_edit",
        ] {
            assert!(!names.iter().any(|n| n == hidden), "{hidden}: {names:?}");
        }
        assert_eq!(reply["result"]["isError"], true, "{reply}");
        assert_eq!(
            reply["result"]["content"][0]["text"],
            "refused inside a C3 child (the working directory is inside a throwaway reviewer worktree)",
            "{reply}"
        );
    }
    // (no call here: outside a child a c3_consult would start a consultation)
    let (names, _) = mcp_tools_and_consult_reply(&by_hand, &env, false);
    assert!(
        names.len() > 10,
        "a hand-made worktree is no child: {names:?}"
    );
    assert!(names.iter().any(|n| n == "c3_finish_task"), "{names:?}");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn mcp_stdio_session() {
    let mut child = c3_command()
        .arg("mcp")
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

    // initialize
    send(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-06-18", "capabilities": {} } }),
    );
    let init = recv(&mut reader);
    assert_eq!(init["id"], 1);
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init["result"]["serverInfo"]["name"], "c3");

    // notifications/initialized (no reply expected)
    send(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    );

    // tools/list
    send(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
    );
    let list = recv(&mut reader);
    assert_eq!(list["id"], 2);
    let names: Vec<String> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert!(names.contains(&"c3_telemetry_status".to_string()));
    assert!(names.contains(&"c3_providers".to_string()));
    assert!(names.contains(&"c3_consult".to_string()));
    assert!(names.contains(&"c3_panel".to_string()));
    assert!(names.contains(&"c3_status".to_string()));
    assert!(names.contains(&"c3_router_explain".to_string()));
    assert!(names.contains(&"c3_router_replay".to_string()));
    // (own-changes) confirming a tampered run's changes as one's own is for the command line only
    let work = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "c3_work")
        .expect("c3_work is listed")
        .to_string();
    assert!(
        !work.contains("own_changes") && !work.contains("own-changes"),
        "{work}"
    );

    // tools/call c3_telemetry_status — always works, sends no network.
    send(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": { "name": "c3_telemetry_status", "arguments": {} } }),
    );
    let tel = recv(&mut reader);
    assert_eq!(tel["id"], 3);
    let text = tel["result"]["content"][0]["text"].as_str().unwrap();
    assert!(!text.is_empty(), "telemetry status produced no text");

    // tools/call c3_providers {short:true, no_network:true}. This shells out to
    // the codex launcher; if codex is not on PATH (CI) the tool reports an error
    // through isError rather than crashing — either outcome is acceptable here.
    send(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": { "name": "c3_providers", "arguments": { "short": true, "no_network": true } } }),
    );
    let prov = recv(&mut reader);
    assert_eq!(prov["id"], 4);
    assert!(prov["result"]["content"][0]["text"].is_string());
    assert!(prov["result"]["isError"].is_boolean());

    // ping
    send(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "id": 5, "method": "ping" }),
    );
    let pong = recv(&mut reader);
    assert_eq!(pong["id"], 5);
    assert!(pong["result"].is_object());

    // unknown method → -32601
    send(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "id": 6, "method": "no/such" }),
    );
    let err = recv(&mut reader);
    assert_eq!(err["error"]["code"], -32601);

    drop(stdin); // closing stdin ends the serve loop
    let _ = child.wait();
}

#[test]
fn mcp_inside_c3_child_restricts_tools_list_and_refuses_mutating_calls() {
    let mut child = c3_command()
        .arg("mcp")
        .env("C3_CHILD", "1")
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
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "c3_finish_task", "arguments": { "status": "done", "message": "x" } }
        }),
    );
    let refused = recv(&mut reader);
    assert_eq!(refused["result"]["isError"], true, "{refused}");
    assert_eq!(
        refused["result"]["content"][0]["text"],
        "refused inside a C3 child (C3_CHILD is set)"
    );

    send(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "c3_telemetry_status", "arguments": {} }
        }),
    );
    let allowed = recv(&mut reader);
    assert_eq!(allowed["result"]["isError"], false, "{allowed}");

    drop(stdin);
    let _ = child.wait();
}
