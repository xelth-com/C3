//! The plugin's SessionStart hook scripts (`plugin/hooks/c3-hook.ps1` and `c3-hook.sh`) forward,
//! as they are, the lines of `c3 hook` that start with `c3: `, `codex-consult: ` or `CI: ` - in the
//! order printed, each once, at most 12 - and then print the waiting rule. (0.2.5) `c3 hook` caps
//! its own lines (400 characters, `crates/c3/src/hook/mod.rs`), so the scripts cut nothing and the
//! two print identical text - non-ASCII lines included. A fake `c3` (named by `C3_EXE`) prints a
//! prepared file; the scripts run as a plugin runs them: the `.ps1` under Windows PowerShell 5.1
//! (Windows only), the `.sh` under `sh` (skipped with a message where there is none).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn scratch_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "c3-hookscripts-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn hooks_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("plugin")
        .join("hooks")
}

/// Forward slashes (an MSYS `sh` takes `C:/...` paths; Unix paths are unchanged).
fn slashes(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn sh_available() -> bool {
    Command::new("sh")
        .args(["-c", "command -v awk >/dev/null && command -v sed >/dev/null && command -v tr >/dev/null && command -v cut >/dev/null"])
        .stdin(Stdio::null())
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// The fake `c3`: prints `out_file`'s bytes whatever it is asked.
fn fake_c3(dir: &Path, sh: bool) -> PathBuf {
    if sh {
        let p = dir.join("fake-c3.sh");
        std::fs::write(&p, "#!/bin/sh\ncat \"$FAKE_C3_OUT\"\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        p
    } else {
        let p = dir.join("fake-c3.cmd");
        std::fs::write(&p, "@echo off\r\ntype \"%FAKE_C3_OUT%\"\r\nexit /b 0\r\n").unwrap();
        p
    }
}

/// The `.ps1` under Windows PowerShell 5.1: stdout with `\n` line ends. `None` off Windows.
fn run_ps1(dir: &Path, output: &str) -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    let out_file = dir.join("c3-out.txt");
    std::fs::write(&out_file, output).unwrap();
    let fake = fake_c3(dir, false);
    let o = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(hooks_dir().join("c3-hook.ps1"))
        .env("C3_EXE", &fake)
        .env("FAKE_C3_OUT", &out_file)
        .env_remove("CLAUDE_PLUGIN_ROOT")
        .stdin(Stdio::null())
        .output()
        .expect("spawn powershell");
    assert!(o.status.success(), "the hook script must exit 0");
    Some(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"))
}

/// The `.sh` under `sh`. `None` (with a message) where there is no `sh`.
fn run_sh(dir: &Path, output: &str) -> Option<String> {
    if !sh_available() {
        eprintln!("skipped: no `sh` (with awk, sed, tr, cut) on PATH");
        return None;
    }
    let out_file = dir.join("c3-out.txt");
    std::fs::write(&out_file, output).unwrap();
    let fake = fake_c3(dir, true);
    let o = Command::new("sh")
        .arg(slashes(&hooks_dir().join("c3-hook.sh")))
        .env("C3_EXE", slashes(&fake))
        .env("FAKE_C3_OUT", slashes(&out_file))
        .env_remove("CLAUDE_PLUGIN_ROOT")
        .stdin(Stdio::null())
        .output()
        .expect("spawn sh");
    assert!(o.status.success(), "the hook script must exit 0");
    Some(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"))
}

/// Both scripts on the same `c3 hook` output; when both ran their texts are identical. Returns the
/// text of whichever ran (at least one must have).
fn forwarded(name: &str, output: &str) -> String {
    let dir = scratch_dir(name);
    let ps = run_ps1(&dir, output);
    let sh = run_sh(&dir, output);
    let _ = std::fs::remove_dir_all(&dir);
    if let (Some(a), Some(b)) = (&ps, &sh) {
        assert_eq!(a, b, "the two scripts printed different text");
    }
    ps.or(sh).expect("neither the .ps1 nor the .sh could run")
}

const RULE_PREFIX: &str = "c3: WAITING RULE (the operator's standing instruction";

/// The printed lines without the two closing rules (the waiting rule is asserted to be last).
fn lines_before_rule(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let last = lines.pop().expect("a waiting rule line");
    assert!(last.starts_with(RULE_PREFIX), "last line: {last}");
    assert!(last.contains("delaySeconds 1800"), "{last}");
    assert_eq!(
        lines.pop().as_deref(),
        Some(c3::hook::GO_AHEAD_RULE),
        "the go-ahead rule stands right before the waiting rule"
    );
    lines
}

#[test]
fn the_scripts_forward_the_status_maintenance_branch_model_and_ci_lines() {
    // (0.2.5) a line longer than c3 hook would print is still forwarded whole: the cap is c3's
    let long = format!("c3: {}", "x".repeat(600));
    // a long non-ASCII line as c3 hook prints it (258 characters, 708 bytes; it ends in ASCII)
    let wide = format!(
        "c3: model settings refreshed - {}{} end",
        "\u{fc}".repeat(150),
        "\u{1F600}".repeat(100)
    );
    let avail = "codex-consult: 2 reviewer(s) available";
    let output = format!(
        "{avail}\n\
         codex-consult: coordinator rules - skill codex-consult:coordinate (or c3 consult --explain coordinate); telemetry: on\n\
         c3: maintenance pass finished - 1 update applied\n\
         c3: 2 branch(es) without a recorded state - c3 branches\n\
         c3: model settings refreshed in this repository - .claude/agents/a.md claude-opus-4-8 -> opus (left uncommitted)\n\
         c3: maintenance pass finished - 1 update applied\n\
         some noise without a known prefix\n\
         c3 hook debug: not forwarded either\n\
         {long}\n\
         {wide}\n\
         CI: the latest completed run on main failed (run 7) - gh run view 7\n"
    );
    let text = forwarded("set", &output);
    let lines = lines_before_rule(&text);
    assert_eq!(
        lines,
        vec![
            avail.to_string(),
            "codex-consult: coordinator rules - skill codex-consult:coordinate (or c3 consult --explain coordinate); telemetry: on".to_string(),
            "c3: maintenance pass finished - 1 update applied".to_string(),
            "c3: 2 branch(es) without a recorded state - c3 branches".to_string(),
            "c3: model settings refreshed in this repository - .claude/agents/a.md claude-opus-4-8 -> opus (left uncommitted)".to_string(),
            long,
            wide,
            "CI: the latest completed run on main failed (run 7) - gh run view 7".to_string(),
        ],
        "{text}"
    );
    assert!(!text.contains("noise"), "noise was forwarded");
}

/// The cut takes the last of the forwarded lines, never the closing rule ([`lines_before_rule`]
/// asserts it).
#[test]
fn the_scripts_forward_at_most_twelve_lines_and_always_the_closing_rule() {
    let output: String = (1..=14).map(|i| format!("c3: line {i}\n")).collect();
    let text = forwarded("twelve", &output);
    let lines = lines_before_rule(&text);
    let want: Vec<String> = (1..=12).map(|i| format!("c3: line {i}")).collect();
    assert_eq!(lines, want, "{text}");
}

#[test]
fn the_scripts_keep_their_fallbacks() {
    // no output at all
    let text = forwarded("empty", "");
    assert_eq!(
        lines_before_rule(&text),
        vec!["c3 hook exited 0 without output".to_string()],
        "{text}"
    );
    // output without any known prefix: its first non-empty line, as it is
    let text = forwarded("noise", "\nerror: something odd\nmore\n");
    assert_eq!(
        lines_before_rule(&text),
        vec!["error: something odd".to_string()],
        "{text}"
    );
    // (F45-4) ...cut at 400 characters by the scripts themselves: a panic or library line that
    // bypassed `c3 hook`'s own cap does not reach the session whole
    let text = forwarded("long-noise", &format!("\n{}\nmore\n", "e".repeat(5000)));
    assert_eq!(lines_before_rule(&text), vec!["e".repeat(400)], "{text}");
}

/// The `.ps1` under Windows PowerShell 5.1 with a fake `c3` that is itself a PowerShell script
/// (`body`): the hook script runs it in-process, so its strings reach the hook as .NET strings (an
/// emoji stays one surrogate pair) and a `throw` in it is an exception inside the hook's `try`.
/// `None` off Windows.
fn run_ps1_script(name: &str, body: &str) -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    let dir = scratch_dir(name);
    let fake = dir.join("fake-c3.ps1");
    std::fs::write(&fake, body).unwrap();
    let o = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(hooks_dir().join("c3-hook.ps1"))
        .env("C3_EXE", &fake)
        .env_remove("CLAUDE_PLUGIN_ROOT")
        .stdin(Stdio::null())
        .output()
        .expect("spawn powershell");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(o.status.success(), "the hook script must exit 0");
    Some(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"))
}

// Windows PowerShell 5.1 drops an empty argument, so an event without a source must pass no `--source`.
#[test]
fn the_ps1_passes_no_source_without_one() {
    let Some(text) = run_ps1_script("source", "Write-Output ('c3: ' + ($args -join ' '))\r\n")
    else {
        eprintln!("skipped: the .ps1 runs on Windows only");
        return;
    };
    let lines = lines_before_rule(&text);
    assert_eq!(lines, ["c3: hook --collab-dir .collab"], "{text}");
}

// (0.2.5; R4, F16-10 / F17-9) The `.ps1` no longer cuts a line - so it can never split a surrogate
// pair: an emoji at UTF-16 units 399-400 (where the old cut fell) is forwarded with the rest of the
// line on the forwarded path; the no-prefix fallback (cut at 400 again, F45-4) stops before it.
#[test]
fn the_ps1_forwards_a_long_line_whole() {
    let Some(text) = run_ps1_script(
        "surrogate",
        "$e = [char]::ConvertFromUtf32(0x1F600)\r\nWrite-Output ('c3: ' + ('x' * 395) + $e + 'tail')\r\n",
    ) else {
        eprintln!("skipped: the .ps1 runs on Windows only");
        return;
    };
    let lines = lines_before_rule(&text);
    assert_eq!(lines.len(), 1, "{text}");
    assert!(
        lines[0].starts_with(&format!("c3: {}", "x".repeat(395))) && lines[0].ends_with("tail"),
        "{text}"
    );
    assert!(!lines[0].ends_with("..."), "{text}");
    let text = run_ps1_script(
        "surrogate-first",
        "$e = [char]::ConvertFromUtf32(0x1F600)\r\nWrite-Output (('y' * 399) + $e + 'z')\r\n",
    )
    .unwrap();
    let lines = lines_before_rule(&text);
    // (F45-4) the fallback is cut at 400 again - before the surrogate pair, never inside it
    assert_eq!(lines, vec!["y".repeat(399)], "{text}");
}

// (R4, F17-9) An exception inside the `.ps1` still ends with the waiting rule, exactly as the normal
// path prints it (the `.sh` always prints it).
#[test]
fn the_ps1_catch_path_prints_the_waiting_rule() {
    let Some(text) = run_ps1_script("catch", "throw 'boom from the fake c3'\r\n") else {
        eprintln!("skipped: the .ps1 runs on Windows only");
        return;
    };
    assert_eq!(
        lines_before_rule(&text),
        vec!["c3: hook check failed - boom from the fake c3".to_string()],
        "{text}"
    );
    let normal = forwarded("catch-normal", "c3: fine\n");
    assert_eq!(
        text.lines().last(),
        normal.lines().last(),
        "the catch path's rule differs from the normal path's"
    );
}

// `c3 hook` cuts its own lines at that length; the scripts' line keeps to it as well.
#[test]
fn the_go_ahead_rule_fits_a_hook_line() {
    assert!(c3::hook::GO_AHEAD_RULE.chars().count() <= c3::hook::MAX_LINE_CHARS);
}

/// The commands of Claude Code's PreToolUse hook (`plugin/hooks/claude-confirm.json`): (tool, command).
fn confirm_hooks() -> Vec<(String, String)> {
    let read = |p: PathBuf| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    };
    // only Claude Code's manifest names the file: Z Code reads hooks/hooks.json too, and knows no `if`
    let manifest = read(hooks_dir().join("../.claude-plugin/plugin.json"));
    assert_eq!(manifest["hooks"], "./hooks/claude-confirm.json");
    assert!(read(hooks_dir().join("hooks.json"))["hooks"]["PreToolUse"].is_null());
    let v = read(hooks_dir().join("claude-confirm.json"));
    let groups = v["hooks"]["PreToolUse"].as_array().unwrap();
    groups
        .iter()
        .map(|g| {
            let tool = g["matcher"].as_str().unwrap();
            let hook = &g["hooks"][0];
            assert_eq!(hook["if"], format!("{tool}(*c3*--yes*)"));
            (
                tool.to_string(),
                hook["command"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// What the hook of `tool` answers to the shell command `command`; `None` where its shell is missing.
fn confirm(tool: &str, hook: &str, command: &str) -> Option<String> {
    use std::io::Write;
    let event = serde_json::json!({
        "hook_event_name": "PreToolUse",
        "tool_name": tool,
        "tool_input": { "command": command }
    });
    let mut cmd = if tool == "Bash" {
        let mut c = Command::new("sh");
        c.args(["-c", hook]);
        c
    } else {
        let mut c = Command::new(if cfg!(windows) { "powershell" } else { "pwsh" });
        c.args(["-NoProfile", "-Command", hook]);
        c
    };
    let mut child = cmd
        .env(
            "CLAUDE_PLUGIN_ROOT",
            slashes(&hooks_dir().join("..").canonicalize().unwrap()).replace("//?/", ""),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let _ = child
        .stdin
        .take()
        .unwrap()
        .write_all(event.to_string().as_bytes());
    let o = child.wait_with_output().unwrap();
    assert!(o.status.success(), "the hook must exit 0");
    assert!(
        o.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

// Claude Code asks the person before a command that sends a text to C3's makers, and only then.
#[test]
fn claude_code_is_told_to_ask_before_a_text_goes_to_the_makers() {
    let hooks = confirm_hooks();
    assert_eq!(
        hooks.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(),
        ["Bash", "PowerShell"]
    );
    for (tool, hook) in &hooks {
        for command in [
            "c3 suggest --kind idea --yes 0a1b2c3d4e5f \"a text\"",
            "cd /x && /usr/local/bin/c3 complain 'a text' --yes",
            "\"C:\\\\tools\\\\c3.exe\" feedback --file t.md --yes 0a1b2c3d4e5f",
            "c3 \\\n  report \\\n  --yes 0a1b2c3d4e5f \"a text\"",
            "c3 idea --yes=0a1b2c3d4e5f x",
        ] {
            let Some(said) = confirm(tool, hook, command) else {
                eprintln!("skipped: no shell for the {tool} hook");
                break;
            };
            let v: serde_json::Value = serde_json::from_str(&said)
                .unwrap_or_else(|e| panic!("{tool}: {command}: {said:?}: {e}"));
            let answer = &v["hookSpecificOutput"];
            assert_eq!(answer["hookEventName"], "PreToolUse", "{v}");
            assert_eq!(answer["permissionDecision"], "ask", "{v}");
            assert!(answer["permissionDecisionReason"].is_string(), "{v}");
        }
        for command in [
            "ls",
            "c3 suggest --kind idea \"a text\"",
            "c3 forget-me --yes",
            "npm init --yes && c3 providers",
            "cat C3-hosts/report.md | tool --yes",
        ] {
            if let Some(said) = confirm(tool, hook, command) {
                assert_eq!(said, "", "{tool}: {command}");
            }
        }
    }
}
