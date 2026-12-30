//! (0.3.1) What a reviewer reads does not stay on disk with the keys in it, and a `claude` reviewer never
//! runs in the live checkout: end to end through the real `c3` binary against a fake codex and a fake
//! claude.
//!
//! Unix only (the fakes are shell scripts). Nothing reaches a real provider or intake.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

/// `turn.sh` beside it, when there, runs before the reply is written.
const CODEX: &str = r#"#!/bin/sh
case "$*" in
*--version*) echo 'codex-cli 0.155.1-fake'; exit 0;;
"login status"*) echo 'Logged in using ChatGPT' >&2; exit 0;;
esac
here="${0%/*}"
cat >/dev/null
echo x >>"$here/turns"
o=""; p=""
for a in "$@"; do [ "$p" = "-o" ] && o="$a"; p="$a"; done
echo '{"type":"thread.started","thread_id":"5f0c1c8e-0000-4000-8000-000000000001"}'
[ -f "$here/turn.sh" ] && . "$here/turn.sh"
[ -n "$o" ] && cp "$here/reply.json" "$o"
echo '{"type":"turn.completed","usage":{"input_tokens":1000,"cached_input_tokens":200,"output_tokens":300,"reasoning_output_tokens":40}}'
exit 0
"#;

const CLAUDE: &str = r#"#!/bin/sh
case "$*" in
*--version*) echo '2.1.285-fake (Claude Code)'; exit 0;;
"auth status"*) echo '{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty","subscriptionType":"max"}'; exit 0;;
esac
here="${0%/*}"
cat >/dev/null
pwd >>"$here/claude-cwd"
echo "$*" | tr '\n' ' ' >>"$here/claude-argv"; echo >>"$here/claude-argv"
id=""; p=""; r=""
for a in "$@"; do
  [ "$p" = "--session-id" ] && id="$a"
  [ "$p" = "--resume" ] && r="$a"
  p="$a"
done
case "$*" in *--fork-session*) r="";; esac
[ -n "$r" ] && id="$r"
[ -n "$id" ] || id="$(cat /proc/sys/kernel/random/uuid)"
echo "{\"type\":\"system\",\"subtype\":\"init\",\"cwd\":\"$PWD\",\"session_id\":\"$id\",\"tools\":[\"Glob\",\"Grep\",\"Read\",\"StructuredOutput\"],\"mcp_servers\":[],\"model\":\"claude-sonnet-5-5\",\"permissionMode\":\"dontAsk\",\"slash_commands\":[],\"apiKeySource\":\"none\",\"output_style\":\"default\",\"agents\":[],\"skills\":[],\"plugins\":[]}"
r="$(cat "$here/reply.json")"
echo "{\"type\":\"assistant\",\"message\":{\"model\":\"claude-sonnet-5-5\",\"content\":[{\"type\":\"text\",\"text\":\"Answer.\"}]},\"session_id\":\"$id\"}"
echo "{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"duration_ms\":10,\"duration_api_ms\":9,\"num_turns\":2,\"result\":\"ok\",\"session_id\":\"$id\",\"total_cost_usd\":0.01,\"usage\":{\"input_tokens\":12,\"cache_creation_input_tokens\":0,\"cache_read_input_tokens\":0,\"output_tokens\":48},\"modelUsage\":{\"claude-sonnet-5-5\":{\"inputTokens\":12,\"outputTokens\":48,\"cacheReadInputTokens\":0,\"cacheCreationInputTokens\":0,\"costUSD\":0.01}},\"permission_denials\":[],\"structured_output\":$r}"
exit 0
"#;

/// The value of the roster's key variable, and one only `.c3/secret-patterns` knows.
const KEY: &str = "q7Zp2Kd9Xw4Lm8Rt5Vb1Nc6Hs3Jf0Gy";
const OWN: &str = "xlt_0123456789abcdef";

fn github() -> String {
    format!("ghp_{}", "a1B2c3D4".repeat(5))
}

fn reply(text: &str) -> String {
    serde_json::json!({"schema_version":"1","verdict":"ADVISE","verdict_reason":"r","reply_markdown":text,
        "findings":[],"prior_findings":[],"unproven":[],"first_run_checklist":[]})
    .to_string()
}

struct Env {
    work: PathBuf,
    repo: PathBuf,
}

fn setup(tag: &str) -> Env {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let work =
        std::env::temp_dir().join(format!("c3-secrets-{tag}-{}-{nanos}", std::process::id()));
    let repo = work.join("repo");
    for d in ["home", "userhome", "repo/.c3", "repo/.collab/t/handoffs"] {
        std::fs::create_dir_all(work.join(d)).unwrap();
    }
    std::fs::write(repo.join("app.txt"), "one\n").unwrap();
    std::fs::write(repo.join(".gitignore"), ".c3/\n.collab/\n").unwrap();
    let e = Env { work, repo };
    e.git(&["init", "-q"]);
    e.git(&["config", "user.email", "t@e.com"]);
    e.git(&["config", "user.name", "T"]);
    e.git(&["add", "app.txt", ".gitignore"]);
    e.git(&["commit", "-q", "-m", "init"]);
    e.put(
        "home/config.toml",
        "model = \"m1\"\n\n[model_providers.P1]\nbase_url = \"https://p1.example.invalid/v1\"\nenv_key = \"RT_FAKE_KEY\"\nwire_api = \"responses\"\n",
    );
    e.put(
        "roster.json",
        r#"{"roster_version":1,"reviewers":[{"provider":"P1","model":"m1","lab":"l"}]}"#,
    );
    e.put("reply.json", &reply("m"));
    e.put("repo/.c3/secret-patterns", "# ours\nxlt_[0-9a-f]{16,}\n");
    for (name, text) in [("fake-codex.sh", CODEX), ("fake-claude.sh", CLAUDE)] {
        e.put(name, text);
        std::fs::set_permissions(e.work.join(name), std::fs::Permissions::from_mode(0o755))
            .unwrap();
    }
    e
}

impl Env {
    fn put(&self, rel: &str, text: &str) {
        std::fs::write(self.work.join(rel), text).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let o = Command::new("git")
            .arg("-C")
            .arg(&self.repo)
            .args(args)
            .output();
        assert!(o.unwrap().status.success(), "git {args:?}");
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_c3"));
        for (k, _) in std::env::vars() {
            if ["CODEX_CONSULT_", "FAKE_", "C3_", "ANTHROPIC_", "CLAUDE"]
                .iter()
                .any(|p| k.starts_with(p))
                || c3_core::host::is_host_marker(&k)
            {
                cmd.env_remove(&k);
            }
        }
        cmd.current_dir(&self.repo)
            .env("CODEX_HOME", self.work.join("home"))
            .env("HOME", self.work.join("userhome"))
            .env("CODEX_CONSULT_EXE", self.work.join("fake-codex.sh"))
            .env("CODEX_CONSULT_CLAUDE_EXE", self.work.join("fake-claude.sh"))
            .env("CODEX_CONSULT_ROSTER", self.work.join("roster.json"))
            .env("CODEX_CONSULT_HEALTH", "none")
            .env("CODEX_CONSULT_TELEMETRY", "off")
            .env("C3_TELEMETRY_HUB", "http://127.0.0.1:9/T")
            .env("C3_PRIORS", "off")
            .env("CODEX_CONSULT_TEST_MODE", "1")
            .env("RT_FAKE_KEY", KEY)
            .args(args)
            .stdin(Stdio::null());
        cmd
    }

    fn c3(&self, args: &[&str]) -> (Option<i32>, String) {
        let o = self.cmd(args).output().expect("run c3");
        (o.status.code(), text(&o))
    }

    fn review(&self, extra: &[&str]) -> (Option<i32>, String) {
        let mut args = vec![
            "consult",
            "--task",
            "t",
            "--provider",
            "P1",
            "--model",
            "m1",
            "--mode",
            "new",
            "--native-effort",
            "high",
            "--prompt",
            "look",
        ];
        args.extend_from_slice(extra);
        self.c3(&args)
    }

    fn claude(&self, extra: &[&str]) -> (Option<i32>, String) {
        let mut args = vec![
            "consult", "--task", "t", "--engine", "claude", "--model", "sonnet", "--prompt", "look",
        ];
        args.extend_from_slice(extra);
        // outside the roster
        let o = self
            .cmd(&args)
            .env("CODEX_CONSULT_ROSTER", "none")
            .output()
            .expect("run c3");
        (o.status.code(), text(&o))
    }

    fn handoffs(&self) -> PathBuf {
        self.repo.join(".collab/t/handoffs")
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.handoffs().join(name)).unwrap_or_default()
    }

    /// Every file below the task directory that holds one of the three secrets.
    fn leaks(&self) -> Vec<String> {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                if e.path().is_dir() {
                    walk(&e.path(), out);
                } else {
                    out.push(e.path());
                }
            }
        }
        let mut files = Vec::new();
        walk(&self.repo.join(".collab/t"), &mut files);
        files
            .into_iter()
            .filter(|p| leaks(&String::from_utf8_lossy(&std::fs::read(p).unwrap())))
            .map(|p| p.display().to_string())
            .collect()
    }

    fn turns(&self) -> usize {
        std::fs::read_to_string(self.work.join("turns"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    fn last(&self) -> Value {
        let t = std::fs::read_to_string(self.repo.join(".collab/t/sessions.json")).unwrap();
        let v: Value = serde_json::from_str(&t).unwrap();
        v["codex"]["consults"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.work);
        }
    }
}

fn leaks(t: &str) -> bool {
    [KEY, OWN, &github()].iter().any(|s| t.contains(s))
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// An event of a tool that printed `out`.
fn printed(out: &str) -> String {
    serde_json::json!({"type":"item.completed","item":{"type":"command_execution","aggregated_output":out}})
        .to_string()
}

fn write_events(e: &Env, lines: &[String]) {
    e.put("lines.jsonl", &(lines.join("\n") + "\n"));
    e.put("turn.sh", "cat \"$here/lines.jsonl\"\n");
}

// A key the reviewer read is in none of the run's files: the stream stays JSON, the reply and the ledger
// lose it too, and the reply file says what was taken out. Without the end-of-run pass every one leaks.
#[test]
fn what_the_reviewer_read_leaves_no_key_behind() {
    let e = setup("stream");
    let gh = github();
    write_events(
        &e,
        &[
            printed(&format!("RT={KEY}\nour {OWN}\n")),
            printed(&format!("start {}", &KEY[..12])),
            printed(&format!("{} end", &KEY[12..])),
            printed(&format!("{{\"nested\": \"{gh}\"}}")),
        ],
    );
    e.put(
        "reply.json",
        &reply(&format!("The file holds {gh} and {KEY}.")),
    );
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    assert!(!leaks(&t), "printed");
    assert_eq!(e.leaks(), Vec::<String>::new());
    let events = e.read("01-codex-reply.events.jsonl");
    assert!(events.contains("<redacted:RT_FAKE_KEY>"), "{events}");
    assert!(!events.contains(&KEY[12..]), "{events}");
    for l in events.lines() {
        serde_json::from_str::<Value>(l).unwrap_or_else(|x| panic!("{x}: {l}"));
    }
    let md = e.read("01-codex-reply.md");
    assert!(
        md.contains("secret-shaped values were taken out of the run's files")
            && md.contains("`01-codex-reply.events.jsonl`: ")
            && md.contains("RT_FAKE_KEY (")
            && md.contains("project (1 line)"),
        "{md}"
    );
    assert!(
        md.contains("Tree: the reviewer ran in the live checkout `"),
        "{md}"
    );
    assert_eq!(e.last()["verdict"], "ADVISE", "{}", e.last());
}

// A stream that cannot be replaced is named in the reply file.
#[test]
fn a_file_that_cannot_be_cleaned_is_named() {
    let e = setup("fail");
    // C3 may still read the stream, but it is a second name of a file it must not replace
    write_events(&e, &[printed("nothing")]);
    e.put(
        "turn.sh",
        &format!(
            "ln -s /nonexistent '{}/01-codex-reply.extra.md'\nmkfifo '{}/x' 2>/dev/null\n",
            e.handoffs().display(),
            e.work.display()
        ),
    );
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    let md = e.read("01-codex-reply.md");
    assert!(
        md.contains(
            "`01-codex-reply.extra.md` could NOT be cleaned of secrets (it is a link or no file)"
        ),
        "{md}"
    );
}

// A run that was cut off leaves its stream raw; the next run of the task cleans it.
#[test]
fn the_next_run_cleans_what_a_dead_run_left() {
    let e = setup("dead");
    write_events(&e, &[printed(&format!("RT={KEY}"))]);
    e.put(
        "turn.sh",
        "cat \"$here/lines.jsonl\"\nkill -9 $PPID\nexit 1\n",
    );
    let _ = e.review(&[]);
    if e.leaks().is_empty() {
        panic!("the dead run left no raw stream, so this test shows nothing");
    }
    std::fs::remove_file(e.work.join("turn.sh")).unwrap();
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!(e.leaks(), Vec::<String>::new());
    assert!(
        t.contains("secret-shaped values were taken out of the run's files - `01-codex-reply.events.jsonl`"),
        "{t}"
    );
}

// A pattern that cannot be used stops every command that would write or send, before anything starts, and
// is named by its line, never by its text.
#[test]
fn a_bad_pattern_line_is_named_and_nothing_starts() {
    let e = setup("pattern");
    e.put("repo/.c3/secret-patterns", "# ours\n\nxlt_(unclosed\n");
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(1), "{t}");
    assert!(
        t.contains("line 3 of .c3/secret-patterns is no valid regular expression"),
        "{t}"
    );
    assert!(!t.contains("unclosed"), "{t}");
    assert_eq!(e.turns(), 0);
    let (code, t) = e.c3(&["finish", "--message", "m", "--status", "s"]);
    assert_eq!(code, Some(1), "{t}");
    assert!(t.contains("line 3 of .c3/secret-patterns"), "{t}");
    // what only prints records goes on
    let (_, t) = e.c3(&["consult", "--task", "t", "--status"]);
    assert!(!t.contains("secret-patterns"), "{t}");
}

// Tracked files with a key, and links that lead out, are named before the reviewer starts; the run goes on.
#[test]
fn tracked_keys_and_links_out_are_named_first() {
    let e = setup("preflight");
    std::fs::write(e.repo.join("deploy.env"), format!("TOKEN={}\n", github())).unwrap();
    std::os::unix::fs::symlink("/etc", e.repo.join("etc")).unwrap();
    e.git(&["add", "deploy.env", "etc"]);
    e.git(&["commit", "-q", "-m", "keys"]);
    let (code, t) = e.review(&["--dry-run"]);
    assert_eq!(code, Some(0), "{t}");
    for want in [
        "WARNING: 1 tracked file(s) hold a key-shaped value",
        "deploy.env",
        "WARNING: 1 tracked link(s) lead out of the repository",
    ] {
        assert!(t.contains(want), "{want}: {t}");
    }
    let (code, t) = e.review(&[]);
    assert_eq!(code, Some(0), "{t}");
    assert!(!leaks(&t), "printed");
    assert_eq!(t.matches("tracked file(s) hold").count(), 1, "{t}");
    let md = e.read("01-codex-reply.md");
    assert!(md.contains("deploy.env") && md.contains(": etc"), "{md}");
    // in a throwaway worktree the link is gone, so it is no warning there
    let (_, t) = e.claude(&["--dry-run"]);
    assert!(
        t.contains("deploy.env") && !t.contains("tracked link(s)"),
        "{t}"
    );
}

#[test]
fn a_scan_lists_places_and_cleans_on_request() {
    let e = setup("scan");
    let raw = printed("a") + "\n" + &printed(&format!("x {KEY}")) + "\n";
    std::fs::write(e.handoffs().join("01-codex-a.events.jsonl"), raw).unwrap();
    std::fs::write(e.handoffs().join("02-codex-a.md"), format!("k {OWN}\n")).unwrap();
    std::fs::write(e.handoffs().join("03-claude-b.md"), "clean\n").unwrap();
    let (code, t) = e.c3(&["consult", "--scan-secrets"]);
    assert_eq!(code, Some(1), "{t}");
    assert!(
        t.contains(".collab/t/handoffs/01-codex-a.events.jsonl:2: RT_FAKE_KEY\n")
            && t.contains(".collab/t/handoffs/02-codex-a.md:1: project\n")
            && !t.contains("03-claude"),
        "{t}"
    );
    assert!(!leaks(&t), "printed");
    assert_eq!(e.leaks().len(), 2);
    let (code, t) = e.c3(&["consult", "--scan-secrets", "--task", "t", "--fix"]);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!(e.leaks(), Vec::<String>::new());
    let (code, t) = e.c3(&["consult", "--scan-secrets", "--task", "t"]);
    assert_eq!(code, Some(0), "{t}");
    // misuse
    let (code, _) = e.c3(&["consult", "--scan-secrets", "--task", "nope"]);
    assert_eq!(code, Some(1));
    let (code, _) = e.c3(&["consult", "--task", "t", "--fix"]);
    assert_eq!(code, Some(1));
}

// (@738) whatever the purpose, a claude reviewer reads a worktree of HEAD; a fork goes back to the path its
// parent ran in, and a thread of the live checkout (an older release's) is not continued.
#[test]
fn a_claude_reviewer_never_runs_in_the_live_checkout() {
    let e = setup("claude");
    std::fs::write(e.repo.join("app.txt"), "uncommitted\n").unwrap();
    let (code, t) = e.claude(&["--purpose", "framing", "--reply-name", "a"]);
    assert_eq!(code, Some(0), "{t}");
    let cwds = || -> Vec<String> {
        std::fs::read_to_string(e.work.join("claude-cwd"))
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect()
    };
    assert!(cwds()[0].contains("c3-kimi-wt-"), "{:?}", cwds());
    assert_eq!(e.last()["worktree"]["reason"], "engine", "{}", e.last());
    let md = e.read("01-claudecode-a.md");
    assert!(
        md.contains("Isolation: the reviewer ran in a throwaway git worktree")
            && md.contains("the reviewer saw the committed HEAD only"),
        "{md}"
    );
    let (code, t) = e.claude(&["--mode", "fork", "--reply-name", "b"]);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!(cwds()[0], cwds()[1], "a fork runs where its session lies");

    // the ledger of a release before: no worktree in the entry
    let p = e.repo.join(".collab/t/sessions.json");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    for c in v["codex"]["consults"].as_array_mut().unwrap() {
        c.as_object_mut().unwrap().remove("worktree");
    }
    std::fs::write(&p, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let (code, t) = e.claude(&["--mode", "fork", "--reply-name", "c"]);
    assert_eq!(code, Some(0), "{t}");
    assert!(
        t.contains("mode fork -> new: the thread ") && t.contains("ran in the live checkout"),
        "{t}"
    );
    let argv = std::fs::read_to_string(e.work.join("claude-argv")).unwrap();
    assert!(!argv.lines().last().unwrap().contains("--resume"), "{argv}");
}

// While a run is alive `--fix` leaves its files alone; a cancelled run leaves no key behind.
#[test]
fn a_live_run_is_left_alone_and_a_cancelled_one_is_cleaned() {
    let e = setup("cancel");
    write_events(&e, &[printed(&format!("RT={KEY}"))]);
    e.put("turn.sh", "cat \"$here/lines.jsonl\"\nsleep 60\n");
    let (code, t) = e.review(&["--detach"]);
    assert_eq!(code, Some(0), "{t}");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while e.leaks().is_empty() {
        assert!(std::time::Instant::now() < until, "no stream was written");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let (code, t) = e.c3(&["consult", "--scan-secrets", "--task", "t", "--fix"]);
    assert_eq!(code, Some(1), "{t}");
    assert!(t.contains("its files are listed, not cleaned"), "{t}");
    assert!(
        !e.leaks().is_empty(),
        "the stream of a live turn was replaced"
    );
    let id = std::fs::read_dir(e.repo.join(".collab/t"))
        .unwrap()
        .flatten()
        .find_map(|f| {
            let n = f.file_name().to_string_lossy().to_string();
            Some(
                n.strip_prefix(".consult.detached-")?
                    .strip_suffix(".status.json")?
                    .to_string(),
            )
        })
        .unwrap();
    let (code, t) = e.c3(&["consult", "--task", "t", "--cancel", "--id", &id]);
    assert_eq!(code, Some(0), "{t}");
    assert_eq!(e.leaks(), Vec::<String>::new(), "{t}");
}
